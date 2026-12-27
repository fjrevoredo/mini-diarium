use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(windows)]
pub(crate) mod win_atomic;

const CONFIG_FILE: &str = "config.json";
const CONFIG_LOCK_FILE: &str = ".config.lock";
const MAX_TEMP_ATTEMPTS: usize = 16;
const ERR_CONFIG_READ: &str = "Could not read the journal configuration";

/// Per-`app_data_dir` serialization lock for `config.json` read-validate-modify-replace
/// transactions.
///
/// # Lock Ordering
/// Across crates, the global lock order is:
/// `jobs` -> `backup_ops` -> `db` -> `paths`
/// and `config_lock` is a leaf lock inside `mini-diarium-core`: a core configuration
/// transaction never acquires or calls back into any `DiaryState` lock (`jobs`,
/// `backup_ops`, `db`, `paths`, `inspection`, `recovery`).
fn config_lock(app_data_dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = app_data_dir
        .canonicalize()
        .unwrap_or_else(|_| app_data_dir.to_path_buf());
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// How [`update_config`] handles a missing `config.json`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MissingConfig {
    /// First-run creation is permitted. If `config.json` already exists on disk,
    /// any read or parse error still fails closed.
    CreateDefault,
    /// `config.json` must already exist, be readable, and parse cleanly.
    RequireExisting,
}

fn find_unique_journal_index(journals: &[JournalConfig], id: &str) -> Result<usize, String> {
    let mut matches = journals
        .iter()
        .enumerate()
        .filter_map(|(i, j)| (j.id == id).then_some(i));
    match (matches.next(), matches.next()) {
        (Some(idx), None) => Ok(idx),
        (None, _) => Err("Journal not found".to_string()),
        (Some(_), Some(_)) => Err("Ambiguous journal ID in configuration".to_string()),
    }
}

fn find_unique_journal_mut<'a>(
    journals: &'a mut [JournalConfig],
    id: &str,
) -> Result<&'a mut JournalConfig, String> {
    let idx = find_unique_journal_index(journals, id)?;
    Ok(&mut journals[idx])
}

/// Migrates a legacy single-`diary_dir` config into the `journals` list in-place.
/// Returns `true` if a migration occurred.
fn migrate_legacy_diary_dir(config: &mut AppConfig) -> bool {
    if config.journals.is_some() {
        return false;
    }
    let Some(dir) = config.diary_dir.clone() else {
        return false;
    };
    let path = PathBuf::from(&dir);
    if !path.is_absolute() {
        return false;
    }
    let id = generate_journal_id();
    let journal = JournalConfig {
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        id: id.clone(),
        name: "My Journal".to_string(),
        path: dir,
        auto_key: None,
        db_filename: None,
        require_all_auth: None,
    };
    config.journals = Some(vec![journal]);
    config.active_journal_id = Some(id);
    true
}

fn read_strict_config_unlocked(app_data_dir: &Path) -> Result<StrictConfig, String> {
    // Bytes, not `String`: invalid UTF-8 then fails inside `from_slice` while the buffer is
    // already owned by the zeroizing wrapper.
    let raw = zeroize::Zeroizing::new(
        std::fs::read(app_data_dir.join(CONFIG_FILE)).map_err(|_| ERR_CONFIG_READ)?,
    );
    let config: AppConfig = serde_json::from_slice(&raw).map_err(|_| ERR_CONFIG_READ)?;
    Ok(StrictConfig(config))
}

fn read_config_for_update_unlocked(
    app_data_dir: &Path,
    missing: MissingConfig,
) -> Result<StrictConfig, String> {
    let path = app_data_dir.join(CONFIG_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let raw = zeroize::Zeroizing::new(bytes);
            let config: AppConfig =
                serde_json::from_slice(&raw).map_err(|_| ERR_CONFIG_READ.to_string())?;
            Ok(StrictConfig(config))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match missing {
            MissingConfig::CreateDefault => Ok(StrictConfig(AppConfig::default())),
            MissingConfig::RequireExisting => Err(ERR_CONFIG_READ.to_string()),
        },
        Err(_) => Err(ERR_CONFIG_READ.to_string()),
    }
}

/// Acquires an OS-level exclusive advisory/mandatory file lock on `{app_data_dir}/.config.lock`
/// (`LockFileEx` on Windows, `flock` on Unix) so two separate processes sharing one `app_data_dir`
/// cannot interleave read-modify-replace transactions on `config.json`.
///
/// Returns `Ok(None)` if `app_data_dir` itself does not exist yet so callers preserve the
/// existing missing-directory error contract without creating directories implicitly.
fn acquire_cross_process_config_lock(app_data_dir: &Path) -> Result<Option<File>, String> {
    if !app_data_dir.is_dir() {
        return Ok(None);
    }
    let lock_path = app_data_dir.join(CONFIG_LOCK_FILE);
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts
        .open(&lock_path)
        .map_err(|e| format!("Failed to open configuration lock file: {e}"))?;
    file.lock()
        .map_err(|e| format!("Failed to acquire cross-process configuration lock: {e}"))?;
    Ok(Some(file))
}

/// Runs a serialized read-validate-modify-replace transaction on `{app_data_dir}/config.json`.
///
/// The closure returns `Ok((dirty, value))`. When `dirty` is `true`, the updated configuration
/// is persisted atomically before releasing the lock. An unreadable or malformed existing file
/// always fails closed without overwriting disk.
fn update_config<T, F>(app_data_dir: &Path, missing: MissingConfig, mutate: F) -> Result<T, String>
where
    F: FnOnce(&mut AppConfig) -> Result<(bool, T), String>,
{
    let lock = config_lock(app_data_dir);
    let _guard = lock
        .lock()
        .map_err(|_| "Configuration lock failed".to_string())?;
    // Check destination type/symlink/read-only before reading so symlinks are never followed
    // and non-regular/read-only destinations surface their specific errors.
    inspect_destination(&app_data_dir.join(CONFIG_FILE))?;
    let _os_lock = acquire_cross_process_config_lock(app_data_dir)?;
    let mut cfg = read_config_for_update_unlocked(app_data_dir, missing)?;
    let (dirty, value) = mutate(&mut cfg.0)?;
    if dirty {
        save_config(app_data_dir, &cfg.0)?;
    }
    Ok(value)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalConfig {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_key: Option<String>, // hex-encoded 32-byte random key; None for password journals
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_backups_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backups_folder: Option<String>,
    /// The folder the user selected for the user backups. Absent = beside the journal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_backups_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db_filename: Option<String>, // e.g. "diary.db"; defaults to "diary.db" when absent
    // TODO: deprecated — migrated to db_settings (v6). Keep for the migration window in unlock_diary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_all_auth: Option<bool>,
}

/// Frontend-facing DTO — safe to send over IPC (raw key never included)
#[derive(Debug, Clone, Serialize)]
pub struct JournalInfo {
    pub user_backups_enabled: bool,
    pub id: String,
    pub name: String,
    pub path: String,
    pub auto_protected: bool, // true if auto_key is set; key itself is never sent
    pub require_all_auth: bool,
    pub db_filename: String, // always populated, defaults to "diary.db" when absent in config
}

impl From<&JournalConfig> for JournalInfo {
    fn from(j: &JournalConfig) -> Self {
        JournalInfo {
            user_backups_enabled: j.user_backups_enabled.unwrap_or(true),
            id: j.id.clone(),
            name: j.name.clone(),
            path: j.path.clone(),
            auto_protected: j.auto_key.is_some(),
            require_all_auth: j.require_all_auth.unwrap_or(false),
            db_filename: j
                .db_filename
                .clone()
                .unwrap_or_else(|| "diary.db".to_string()),
        }
    }
}

/// Recoverable marker for an in-progress local-only journal creation.
///
/// Persisted atomically in `config.json` alongside the attempt's `auto_key` before
/// publishing the staged database file, and retired once publication completes.
/// Contains no key material or entry content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLocalCreation {
    pub journal_id: String,
    pub attempt_id: String,
    pub staged_filename: String,
    pub target_db_path: String,
}

/// Recoverable marker for an in-progress journal directory move.
///
/// Persisted atomically alongside the updated journal location in `config.json` before
/// retiring the original source file and backup folder. Retired once original cleanup
/// completes (or reconciled on restart). Contains no key material or entry content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingJournalMove {
    pub journal_id: String,
    pub move_id: String,
    pub old_db_path: String,
    pub new_db_path: String,
    pub old_backups_dir: String,
    pub new_backups_dir: String,
    pub move_backups: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct AppConfig {
    diary_dir: Option<String>,
    journals: Option<Vec<JournalConfig>>,
    active_journal_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pending_local_creations: Vec<PendingLocalCreation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pending_journal_moves: Vec<PendingJournalMove>,
}

/// Generates a random 16-char hex string for use as a journal ID.
pub fn generate_journal_id() -> String {
    let bytes: [u8; 8] = rand::random();
    hex::encode(bytes)
}

fn load_config(app_data_dir: &Path) -> AppConfig {
    let lock = config_lock(app_data_dir);
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    read_strict_config_unlocked(app_data_dir)
        .map(|mut s| std::mem::take(&mut s.0))
        .unwrap_or_default()
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            if let Err(e) = std::fs::remove_file(&self.path) {
                log::warn!("Failed to remove temporary config file: {e}");
            }
        }
    }
}

/// Inspects `config_path` without following symlinks.
///
/// Returns `Ok(false)` when absent (first creation), `Ok(true)` when it is a writable
/// regular file, and `Err` for symlinks, non-regular files, or read-only files so an
/// atomic replacement can never bypass existing restrictions.
fn inspect_destination(config_path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(config_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("Failed to inspect config: {e}")),
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("Refusing to replace config symlink".to_string());
            }
            if !meta.is_file() {
                return Err("Config path is not a regular file".to_string());
            }
            if meta.permissions().readonly() {
                return Err("Config file is read-only".to_string());
            }
            Ok(true)
        }
    }
}

fn create_private_temp_file(dir: &Path) -> Result<(PathBuf, File), String> {
    for _ in 0..MAX_TEMP_ATTEMPTS {
        let suffix = hex::encode(rand::random::<[u8; 8]>());
        let temp_path = dir.join(format!(".{CONFIG_FILE}.{suffix}.tmp"));
        let opened = open_private_new_file(&temp_path);
        match opened {
            Ok(file) => return Ok((temp_path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create temporary config file: {e}")),
        }
    }
    Err("Failed to allocate unique temporary config file".to_string())
}

fn open_private_new_file(path: &Path) -> std::io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }
    #[cfg(windows)]
    {
        win_atomic::create_private_temp_file(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    }
}

fn write_and_sync_file(file: &mut File, bytes: &[u8]) -> Result<(), String> {
    file.write_all(bytes)
        .map_err(|e| format!("Failed to write config: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("Failed to sync config: {e}"))?;
    Ok(())
}

fn replace_config_file(temp: &Path, dest: &Path, dest_existed: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_atomic::replace_file(temp, dest, dest_existed)
            .map_err(|e| format!("Failed to replace config: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = dest_existed;
        std::fs::rename(temp, dest).map_err(|e| format!("Failed to replace config: {e}"))
    }
}

/// Best-effort directory fsync on Unix after rename.
///
/// Post-rename directory sync cannot roll back an already-committed rename; it only
/// hardens the directory entry against power loss.
fn fsync_dir(dir: &Path) {
    #[cfg(unix)]
    {
        if let Ok(handle) = File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
}

/// Atomically writes `bytes` to `{app_data_dir}/config.json` via a private sibling temp file.
///
/// RAII cleans up the temp file on any in-process error or panic (closing the file handle
/// before removal on Windows). Abrupt process termination (`SIGKILL`/power loss) cannot
/// run `Drop`, which is an inherent OS limitation.
fn write_config_atomic_with<W, R>(
    app_data_dir: &Path,
    bytes: &[u8],
    write_and_sync: W,
    replace: R,
) -> Result<(), String>
where
    W: FnOnce(&mut File, &[u8]) -> Result<(), String>,
    R: FnOnce(&Path, &Path, bool) -> Result<(), String>,
{
    let config_path = app_data_dir.join(CONFIG_FILE);
    let dest_existed = inspect_destination(&config_path)?;
    let (temp_path, file) = create_private_temp_file(app_data_dir)?;
    let mut guard = TempFileGuard::new(temp_path.clone());

    // Drop the handle before returning on error or calling `replace`, because Windows
    // refuses to remove or replace a file with an open write handle.
    let write_result = {
        let mut file = file;
        write_and_sync(&mut file, bytes)
    };
    write_result?;

    replace(&temp_path, &config_path, dest_existed)?;
    guard.disarm();
    fsync_dir(app_data_dir);
    Ok(())
}

fn save_config(app_data_dir: &Path, config: &AppConfig) -> Result<(), String> {
    let json = zeroize::Zeroizing::new(
        serde_json::to_string_pretty(config)
            .map_err(|e| format!("Failed to serialize config: {e}"))?,
    );
    write_config_atomic_with(
        app_data_dir,
        json.as_bytes(),
        write_and_sync_file,
        replace_config_file,
    )
}

/// Reads the saved diary directory from `{app_data_dir}/config.json`.
/// Returns `None` if the file doesn't exist, is unreadable, or has no `diary_dir` set.
pub fn load_diary_dir(app_data_dir: &Path) -> Option<PathBuf> {
    let config = load_config(app_data_dir);
    config
        .diary_dir
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Persists the chosen diary directory to `{app_data_dir}/config.json`.
/// Merges with any existing config keys so future fields are preserved.
pub fn save_diary_dir(app_data_dir: &Path, diary_dir: &Path) -> Result<(), String> {
    let dir_str = diary_dir
        .to_str()
        .ok_or("Path is not valid UTF-8")?
        .to_string();
    update_config(app_data_dir, MissingConfig::CreateDefault, |config| {
        config.diary_dir = Some(dir_str);
        Ok((true, ()))
    })
}

/// Loads the list of configured journals.
///
/// - If `journals` is present in config, returns it as-is.
/// - If `journals` is absent but `diary_dir` exists (legacy), auto-migrates by creating
///   a single journal named "My Journal" and persists the migration atomically.
/// - If neither exists (fresh install) or the file is unreadable, returns an empty vec
///   without overwriting `config.json`.
pub fn load_journals(app_data_dir: &Path) -> Vec<JournalConfig> {
    {
        let lock = config_lock(app_data_dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(cfg) = read_strict_config_unlocked(app_data_dir) else {
            return Vec::new();
        };
        if let Some(journals) = cfg.0.journals.clone() {
            return journals;
        }
        if cfg.0.diary_dir.is_none() {
            return Vec::new();
        }
    }
    // Route legacy `diary_dir` -> `journals` migration through the full cross-process
    // serialized `update_config` transaction so concurrent processes cannot interleave.
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        if let Some(journals) = config.journals.clone() {
            return Ok((false, journals));
        }
        if migrate_legacy_diary_dir(config) {
            let journals = config.journals.clone().unwrap_or_default();
            return Ok((true, journals));
        }
        Ok((false, Vec::new()))
    })
    .unwrap_or_default()
}

/// Persists the full journal list and active journal id.
/// Also updates `diary_dir` to match the active journal's path for downgrade compat.
pub fn save_journals(
    app_data_dir: &Path,
    journals: &[JournalConfig],
    active_id: &str,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::CreateDefault, |config| {
        config.journals = Some(journals.to_vec());
        config.active_journal_id = Some(active_id.to_string());

        // Keep diary_dir in sync with active journal for backward compat
        if let Some(active) = journals.iter().find(|j| j.id == active_id) {
            config.diary_dir = Some(active.path.clone());
        }
        Ok((true, ()))
    })
}

/// Runs a serialized mutation over the journal list and active journal ID.
///
/// When `allow_create` is `true`, a missing `config.json` starts empty (and legacy
/// `diary_dir` configs are migrated in-place). When `false`, `config.json` must already
/// exist and parse cleanly. In both cases, an existing unreadable or malformed file fails
/// closed without writing.
pub fn mutate_journals<T, F>(
    app_data_dir: &Path,
    allow_create: bool,
    mutate: F,
) -> Result<T, String>
where
    F: FnOnce(&mut Vec<JournalConfig>, &mut Option<String>) -> Result<(bool, T), String>,
{
    let missing = if allow_create {
        MissingConfig::CreateDefault
    } else {
        MissingConfig::RequireExisting
    };
    update_config(app_data_dir, missing, |config| {
        let migrated = migrate_legacy_diary_dir(config);
        let journals = config.journals.get_or_insert_with(Vec::new);
        let (changed, value) = mutate(journals, &mut config.active_journal_id)?;
        if changed || migrated {
            if let Some(active_id) = config.active_journal_id.as_deref() {
                if let Some(active) = journals.iter().find(|j| j.id == active_id) {
                    config.diary_dir = Some(active.path.clone());
                }
            }
            Ok((true, value))
        } else {
            Ok((false, value))
        }
    })
}

/// Atomically renames a registered journal under the configuration serialization boundary.
pub fn rename_journal(app_data_dir: &Path, id: &str, name: String) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let journal = find_unique_journal_mut(journals, id)?;
        journal.name = name;
        Ok((true, ()))
    })
}

/// Validates and selects `id` as the active journal in one serialized read-validate-write.
///
/// Rejects missing or ambiguous IDs and invalid filenames before persisting, and returns
/// the persisted [`JournalConfig`] so callers can publish in-memory paths without a second read.
pub fn select_active_journal(app_data_dir: &Path, id: &str) -> Result<JournalConfig, String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let journal = find_unique_journal_mut(journals, id)?.clone();
        registered_paths(&journal)?;
        config.active_journal_id = Some(id.to_string());
        config.diary_dir = Some(journal.path.clone());
        Ok((true, journal))
    })
}

/// The folder a brand-new journal should be created in when the user has not picked one.
///
/// Exists so Flatpak's dialog-free create form always has a known-good starting point without
/// ever touching a folder chooser. On Flatpak the chooser opens the XDG document portal for
/// anything outside the sandbox, and the `/run/user/*/doc/` handle it hands back is per-grant:
/// stored as a journal's permanent location it stops resolving later. Everywhere else this is
/// only the pre-filled `defaultPath` of a native save dialog the user still sees and can
/// redirect; `add_journal` separately refuses portal handles regardless of how a path arrived.
///
/// Inside the documents directory the folder is `Fenmark`, unless a `Mini Diarium` folder from
/// before the rename already exists there: then that folder is kept, so an existing user does
/// not get a second, empty sibling folder (the caller creates the returned folder eagerly).
///
/// `documents_dir` and `is_dir` are parameters rather than being resolved here so this stays
/// pure and directly testable — the caller supplies the platform lookup and the directory check.
pub fn default_journal_dir(
    app_data_dir: &Path,
    documents_dir: Option<&Path>,
    is_dir: impl Fn(&Path) -> bool,
) -> PathBuf {
    match documents_dir {
        Some(docs) => documents_journal_dir(docs, is_dir),
        None => app_data_dir.join("journals"),
    }
}

/// The journal folder inside the documents directory: the pre-rename `Mini Diarium` folder when
/// it already exists, `Fenmark` otherwise.
///
/// Legacy fallback from the Mini Diarium -> Fenmark rename, kept in its own function so it can be
/// deleted on its own. Temporary: remove it after a few releases (tracked in docs/todo/TODO.md,
/// "legacy default journal folder"); `default_journal_dir` then joins `JOURNAL_FOLDER_NAME`.
fn documents_journal_dir(docs: &Path, is_dir: impl Fn(&Path) -> bool) -> PathBuf {
    let legacy = docs.join(LEGACY_JOURNAL_FOLDER_NAME);
    if is_dir(&legacy) {
        legacy
    } else {
        docs.join(JOURNAL_FOLDER_NAME)
    }
}

/// Name of the default journal folder inside the user's documents directory.
const JOURNAL_FOLDER_NAME: &str = "Fenmark";

/// Default journal folder name used before the rename to Fenmark; still honoured when present.
const LEGACY_JOURNAL_FOLDER_NAME: &str = "Mini Diarium";

/// Longest journal database filename accepted, in UTF-8 bytes.
///
/// File systems cap one name at 255 units: bytes on ext4 and APFS, UTF-16 code units on NTFS.
/// A name's UTF-8 length is never smaller than its UTF-16 length, so a byte cap holds on
/// every platform. The database also gets sibling files named after it — SQLite's
/// `-journal`/`-wal`/`-shm`, the restore stage `.restoring.tmp`, the directory-move stage
/// `.staging` — so the cap leaves room for the longest of those suffixes, with a margin.
const MAX_DB_FILENAME_BYTES: usize = 200;

/// Longest saved journal database filename that is still used, in UTF-8 bytes.
///
/// Versions before 0.7.5 registered names up to about 247 bytes, and those journals still
/// work on disk, so a saved name is held to a looser cap than a new one. 233 is the longest
/// name for which every sibling file fits in 255 bytes: the longest one is the SQLite rollback
/// journal of the restore stage, `<name>.restoring.tmp-journal` (22 more bytes).
const MAX_DB_FILENAME_BYTES_IN_USE: usize = 233;

/// Windows device names. A path component matching one of these — with or without an
/// extension — cannot be created on Windows at all.
pub(crate) const RESERVED_DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The error `validate_db_filename` returns. It must not start with `"Failed to"`: the
/// frontend maps that prefix to a filesystem-permissions message.
const ERR_INVALID_DB_FILENAME: &str = "Invalid journal filename";

/// Checks that `name` is usable as a journal's database filename, without changing it.
///
/// The filename comes from a native file dialog or from the Flatpak create form's free-text
/// Filename field. The picker checks the exact path it will register, so this only accepts or
/// refuses: a rewritten name would register a different file than the one the user picked.
///
/// Refused everywhere: an empty name, `.` and `..`, the separators `/` and `\` (either would
/// escape the chosen folder on some platform, and a config.json may move between platforms),
/// control characters, and names longer than [`MAX_DB_FILENAME_BYTES`] UTF-8 bytes (a saved
/// name is held to [`MAX_DB_FILENAME_BYTES_IN_USE`] instead). Refused on
/// Windows only, where the filesystem cannot hold them: the reserved characters
/// `< > : " | ? *`, trailing dots and spaces (Windows drops them, so `"Work."` and `"Work"`
/// would be one file), and the device names (`CON`, `NUL`, `COM1`…). These are legal names on
/// Linux and macOS, so a file the user picked there is not refused.
///
/// The rules are this host's, so a `config.json` written on another OS is checked again when
/// it is used — see [`journal_db_paths`].
pub fn validate_db_filename(name: &str) -> Result<(), String> {
    check_db_filename(name, FilenameCheck::Register)
}

/// Which length cap a filename check applies. Every other rule is the same for both.
#[derive(Clone, Copy)]
enum FilenameCheck {
    /// A name about to be registered: [`MAX_DB_FILENAME_BYTES`].
    Register,
    /// A name already saved in `config.json`: [`MAX_DB_FILENAME_BYTES_IN_USE`].
    Use,
    Folder,
}

/// Whether `name` is one safe file name on every platform, so that joining it to a folder stays
/// in that folder. A name such as `C:x.rhai` or `a:b.rhai` is not, because of Windows.
pub(crate) fn is_portable_file_name(name: &str) -> bool {
    is_valid_db_filename(name, true, FilenameCheck::Folder)
}

fn check_db_filename(name: &str, check: FilenameCheck) -> Result<(), String> {
    if is_valid_db_filename(name, cfg!(windows), check) {
        Ok(())
    } else {
        Err(ERR_INVALID_DB_FILENAME.to_string())
    }
}

/// The rules behind [`validate_db_filename`] and [`journal_db_paths`], with the Windows set as
/// a parameter so tests cover both rule sets on every platform.
fn is_valid_db_filename(name: &str, windows_rules: bool, check: FilenameCheck) -> bool {
    if matches!(name, "" | "." | "..") {
        return false;
    }
    let max_bytes = match check {
        FilenameCheck::Folder => 255,
        FilenameCheck::Register => MAX_DB_FILENAME_BYTES,
        FilenameCheck::Use => MAX_DB_FILENAME_BYTES_IN_USE,
    };
    if name.len() > max_bytes {
        return false;
    }
    if name
        .chars()
        .any(|ch| ch == '/' || ch == '\\' || ch.is_control())
    {
        return false;
    }
    if !windows_rules {
        return true;
    }

    if name
        .chars()
        .any(|ch| matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    if name.ends_with(['.', ' ']) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name);
    !RESERVED_DEVICE_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

/// The database path and backups folder of a journal stored in `dir` as `db_filename`
/// (`None` means `diary.db`).
///
/// Every live database path built from saved config goes through here. `config.json` can be
/// copied from another OS, where a name such as `..\other.db` or `C:x.db` is one ordinary
/// component; joined on this host it would leave `dir`. So the filename is checked with this
/// host's [`validate_db_filename`] rules and refused, never rewritten or redirected. Only the
/// length cap differs: a saved name may be up to [`MAX_DB_FILENAME_BYTES_IN_USE`] bytes, so a
/// journal registered by an older version with a longer name keeps working.
pub fn journal_db_paths(
    dir: &Path,
    db_filename: Option<&str>,
) -> Result<(PathBuf, PathBuf), String> {
    let db_filename = db_filename.unwrap_or("diary.db");
    check_db_filename(db_filename, FilenameCheck::Use)?;
    let stem = Path::new(db_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("diary");
    backup_folder(dir, stem).map(|folder| (dir.join(db_filename), folder))
}

fn backup_folder(dir: &Path, name: &str) -> Result<PathBuf, String> {
    check_db_filename(name, FilenameCheck::Folder)?;
    Ok(dir.join("backups").join(name))
}

/// Resolve the saved folder after validating it as a single component.
pub fn registered_paths(j: &JournalConfig) -> Result<(PathBuf, PathBuf), String> {
    let (db, mut backups) = journal_db_paths(Path::new(&j.path), j.db_filename.as_deref())?;
    if let Some(name) = &j.backups_folder {
        backups = backup_folder(Path::new(&j.path), name)?;
    }
    Ok((db, backups))
}

/// Reserve a unique component even on case-insensitive volumes.
pub fn assign_backup_folder(
    j: &mut JournalConfig,
    others: &[JournalConfig],
    recover: bool,
) -> Result<(), String> {
    let (db, folder) = registered_paths(j)?;
    let parent = folder.parent().ok_or(ERR_INVALID_DB_FILENAME)?;
    let dir = Path::new(&j.path);
    let canonical = dir.canonicalize().ok();
    let mut used = std::collections::HashSet::new();
    for other in others {
        if other.path == j.path
            || canonical
                .as_ref()
                .is_some_and(|p| Path::new(&other.path).canonicalize().as_ref().ok() == Some(p))
        {
            if let Ok((_, path)) = registered_paths(other) {
                used.insert(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                );
            }
        }
    }
    let file = db
        .file_name()
        .ok_or(ERR_INVALID_DB_FILENAME)?
        .to_string_lossy();
    let candidate = format!("{file}.backups");
    let taken = |s: &str| used.contains(&s.to_lowercase());
    let preferred = folder
        .file_name()
        .ok_or(ERR_INVALID_DB_FILENAME)?
        .to_string_lossy();
    let readded = recover
        && j.backups_folder.is_none()
        && !taken(&candidate)
        && parent.join(&candidate).is_dir();
    if !taken(&preferred) && !readded {
        return Ok(());
    }
    let mut name = candidate;
    for n in 2.. {
        if !taken(&name) {
            break;
        }
        name = format!("{file}-{n}.backups");
    }
    check_db_filename(&name, FilenameCheck::Folder)?;
    j.backups_folder = Some(name);
    Ok(())
}

pub fn user_backups_enabled(dir: &Path, id: Option<&str>) -> bool {
    let Some(id) = id else { return true };
    read_strict_config(dir)
        .ok()
        .and_then(|cfg| {
            cfg.journals()
                .iter()
                .find(|j| j.id == id)
                .and_then(|j| j.user_backups_enabled)
        })
        .unwrap_or(true)
}

pub fn set_user_backups_enabled(dir: &Path, id: &str, enabled: bool) -> Result<(), String> {
    update_config(dir, MissingConfig::RequireExisting, |cfg| {
        let journals = cfg.journals.as_mut().ok_or("Journal not found")?;
        let j = find_unique_journal_mut(journals, id)?;
        j.user_backups_enabled = Some(enabled);
        Ok((true, ()))
    })
}

/// Saves the folder for the user backups of journal `id`, or clears it with `None`.
///
/// `folder` is stored as given: the user must recognize the path later. On a return to the
/// default store the default component is assigned again, because another journal in the same
/// folder can have taken it in the meantime. The other journals are compared by their
/// registered default location.
pub fn set_user_backups_dir(dir: &Path, id: &str, folder: Option<&Path>) -> Result<(), String> {
    update_config(dir, MissingConfig::RequireExisting, |cfg| {
        let journals = cfg.journals.as_mut().ok_or("Journal not found")?;
        let index = find_unique_journal_index(journals, id)?;
        match folder {
            Some(folder) => {
                let text = folder.to_str().ok_or("Path is not valid UTF-8")?;
                crate::backup::ExternalStore::new(dir, id, folder)?;
                journals[index].user_backups_dir = Some(text.to_string());
            }
            None => {
                let mut journal = journals.remove(index);
                use_default_store(&mut journal, journals)?;
                journals.insert(index, journal);
            }
        }
        Ok((true, ()))
    })
}

fn use_default_store(journal: &mut JournalConfig, others: &[JournalConfig]) -> Result<(), String> {
    journal.user_backups_dir = None;
    assign_backup_folder(journal, others, false)
}

/// The default store that journal `id` gets from [`set_user_backups_dir`] with `None`. The
/// files are copied there before the setting changes.
pub fn default_store_on_return(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let (mut own, others): (Vec<_>, Vec<_>) =
        strict_journals(dir)?.into_iter().partition(|j| j.id == id);
    let journal = own.first_mut().ok_or("Journal not found")?;
    use_default_store(journal, &others)?;
    Ok(registered_paths(journal)?.1)
}

/// The external store of `j`, or `None` when its user backups are beside the journal.
///
/// A saved folder that this host cannot use (a `config.json` copied from another operating
/// system, or a journal id that is not a safe folder name) also gives `None`: the default
/// store keeps the journal protected.
pub fn external_store(app: &Path, j: &JournalConfig) -> Option<crate::backup::ExternalStore> {
    let folder = j.user_backups_dir.as_deref()?;
    crate::backup::ExternalStore::new(app, &j.id, Path::new(folder))
        .map_err(|_| log::warn!("The saved backup folder is not usable; using the default folder"))
        .ok()
}

/// Path prefixes handed out by the XDG document portal under Flatpak.
///
/// A path below one of these is a per-grant FUSE handle that stops resolving once the grant
/// lapses, so it must never be stored as a permanent location. Plain prefix matching needs no
/// `#[cfg]`: these paths cannot occur on Windows or macOS.
const PORTAL_PATH_PREFIXES: [&str; 2] = ["/run/user/", "/run/flatpak/doc/"];

/// Whether `path` is an XDG-document-portal handle rather than a durable location.
pub fn is_portal_path(path: &str) -> bool {
    if let Some(rest) = path.strip_prefix(PORTAL_PATH_PREFIXES[0]) {
        // /run/user/<uid>/doc/... — only the doc subtree is a portal handle.
        if let Some((_uid, tail)) = rest.split_once('/') {
            return tail == "doc" || tail.starts_with("doc/");
        }
        return false;
    }
    path.starts_with(PORTAL_PATH_PREFIXES[1])
}

pub fn strict_journals(dir: &Path) -> Result<Vec<JournalConfig>, String> {
    let lock = config_lock(dir);
    let _guard = lock
        .lock()
        .map_err(|_| "Configuration lock failed".to_string())?;
    let path = dir.join(CONFIG_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let raw = zeroize::Zeroizing::new(bytes);
            let cfg: AppConfig =
                serde_json::from_slice(&raw).map_err(|_| ERR_CONFIG_READ.to_string())?;
            let strict = StrictConfig(cfg);
            Ok(strict.journals().to_vec())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(_) => Err(ERR_CONFIG_READ.to_string()),
    }
}

pub fn repair_backup_folders(dir: &Path) -> Result<(), String> {
    update_config(dir, MissingConfig::CreateDefault, |cfg| {
        let Some(journals) = cfg.journals.as_mut() else {
            return Ok((false, ()));
        };
        let mut changed = false;
        for i in 0..journals.len() {
            let (before, tail) = journals.split_at_mut(i);
            let j = &mut tail[0];
            if registered_paths(j).is_err() {
                continue;
            }
            let old = j.backups_folder.clone();
            assign_backup_folder(j, before, false)?;
            changed |= old != j.backups_folder;
        }
        Ok((changed, ()))
    })
}

pub fn load_active_journal_id(app_data_dir: &Path) -> Option<String> {
    load_config(app_data_dir).active_journal_id
}

/// A strictly parsed `config.json` whose device-key strings are zeroized when it drops.
///
/// The parse covers every journal in the file, so every journal's `auto_key` is wiped, not
/// only the one the caller reads.
struct StrictConfig(AppConfig);

impl StrictConfig {
    fn journals(&self) -> &[JournalConfig] {
        self.0.journals.as_deref().unwrap_or(&[])
    }
}

impl Drop for StrictConfig {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        for journal in self.0.journals.iter_mut().flatten() {
            if let Some(key) = journal.auto_key.as_mut() {
                key.zeroize();
            }
        }
    }
}

/// Reads and parses `config.json`, failing closed. The raw JSON buffer is zeroized on every
/// exit path.
fn read_strict_config(app_data_dir: &Path) -> Result<StrictConfig, String> {
    let lock = config_lock(app_data_dir);
    let _guard = lock
        .lock()
        .map_err(|_| "Configuration lock failed".to_string())?;
    read_strict_config_unlocked(app_data_dir)
}

/// Reads the legacy `config.json` `require_all_auth` flag of the journal whose database is
/// `db_path`, failing closed.
///
/// The journal is found by its database path (`path` + `db_filename`, built with
/// [`journal_db_paths`]), not by `active_journal_id`, so a config whose active id names a
/// different journal cannot supply the flag. Unlike [`load_journals`], which treats an
/// unreadable or malformed file as empty, this returns `Err` when `config.json` cannot be
/// read or parsed, or when not exactly one listed journal has that database path. A policy
/// decision that must not assume "off" when it cannot tell uses this reader
/// (`auth::replace_password_with_key_file`). It never writes.
pub fn load_legacy_require_all_auth_for_db_path(
    app_data_dir: &Path,
    db_path: &Path,
) -> Result<bool, String> {
    const ERR: &str = "Could not read the journal configuration";
    let config = read_strict_config(app_data_dir)?;
    let mut matching = config.journals().iter().filter(|j| {
        journal_db_paths(Path::new(&j.path), j.db_filename.as_deref())
            .is_ok_and(|(path, _)| path == db_path)
    });
    match (matching.next(), matching.next()) {
        (Some(journal), None) => Ok(journal.require_all_auth.unwrap_or(false)),
        _ => Err(ERR.to_string()),
    }
}

/// Reads the device key of the journal whose database file is `db_path`, matched by path
/// like [`load_legacy_require_all_auth_for_db_path`].
///
/// `Ok(None)` when that journal has no device key (it is not local-only). `Err` when the
/// configuration cannot be read, no single journal matches, or the stored key is malformed.
pub fn load_auto_key_for_db_path(
    app_data_dir: &Path,
    db_path: &Path,
) -> Result<Option<zeroize::Zeroizing<[u8; 32]>>, String> {
    const ERR: &str = "Could not read the journal configuration";
    let config = read_strict_config(app_data_dir)?;
    let mut matching = config.journals().iter().filter(|j| {
        journal_db_paths(Path::new(&j.path), j.db_filename.as_deref())
            .is_ok_and(|(path, _)| path == db_path)
    });
    let journal = match (matching.next(), matching.next()) {
        (Some(journal), None) => journal,
        _ => return Err(ERR.to_string()),
    };
    let Some(hex_key) = journal.auto_key.as_deref() else {
        return Ok(None);
    };
    // Decodes straight into the zeroizing array; a wrong length or bad hex is an error.
    let mut key = zeroize::Zeroizing::new([0u8; 32]);
    hex::decode_to_slice(hex_key, key.as_mut()).map_err(|_| ERR)?;
    Ok(Some(key))
}

/// Persists just the active journal ID (convenience for switch_journal).
///
/// Fails closed if `config.json` is missing, unreadable, malformed, or if `id` does not
/// match a unique registered journal.
pub fn save_active_journal_id(app_data_dir: &Path, id: &str) -> Result<(), String> {
    select_active_journal(app_data_dir, id).map(|_| ())
}

/// Saves the auto_key hex for a specific journal. Pass `None` to clear it.
///
/// Fails closed if `config.json` is missing, unreadable, malformed, or if `journal_id`
/// does not match a unique registered journal.
pub fn save_journal_auto_key(
    app_data_dir: &Path,
    journal_id: &str,
    auto_key_hex: Option<&str>,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let j = find_unique_journal_mut(journals, journal_id)?;
        j.auto_key = auto_key_hex.map(|s| s.to_string());
        Ok((true, ()))
    })
}

/// Clears `auto_key` for `journal_id` only when its registered database path matches `db_path`.
pub fn clear_journal_auto_key_for_path(
    app_data_dir: &Path,
    journal_id: &str,
    db_path: &Path,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let j = find_unique_journal_mut(journals, journal_id)?;
        let (registered_db, _) = registered_paths(j)?;
        if registered_db != db_path {
            return Err("Journal path mismatch in configuration".to_string());
        }
        j.auto_key = None;
        Ok((true, ()))
    })
}

/// Sets or clears the `require_all_auth` flag for a specific journal.
/// Pass `enabled = true` to require all auth methods; `false` clears the flag.
///
/// Fails closed if `config.json` is missing, unreadable, malformed, or if `journal_id`
/// does not match a unique registered journal.
pub fn set_journal_require_all_auth(
    app_data_dir: &Path,
    journal_id: &str,
    enabled: bool,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let j = find_unique_journal_mut(journals, journal_id)?;
        j.require_all_auth = if enabled { Some(true) } else { None };
        Ok((true, ()))
    })
}

/// Pending local-creation marker paired with its decoded 32-byte device key (if present).
pub type PendingCreationWithKey = (PendingLocalCreation, Option<zeroize::Zeroizing<[u8; 32]>>);

/// Returns any pending local creation marker for `journal_id` together with the journal's
/// decoded `auto_key` (if present and valid 32-byte hex).
pub fn pending_local_creation(
    app_data_dir: &Path,
    journal_id: &str,
) -> Result<Option<PendingCreationWithKey>, String> {
    let lock = config_lock(app_data_dir);
    let _guard = lock
        .lock()
        .map_err(|_| "Configuration lock failed".to_string())?;
    let path = app_data_dir.join(CONFIG_FILE);
    let cfg = match std::fs::read(&path) {
        Ok(bytes) => {
            let raw = zeroize::Zeroizing::new(bytes);
            let parsed: AppConfig =
                serde_json::from_slice(&raw).map_err(|_| ERR_CONFIG_READ.to_string())?;
            StrictConfig(parsed)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ERR_CONFIG_READ.to_string()),
    };
    let Some(attempt) = cfg
        .0
        .pending_local_creations
        .iter()
        .find(|p| p.journal_id == journal_id)
        .cloned()
    else {
        return Ok(None);
    };
    let key = cfg
        .journals()
        .iter()
        .find(|j| j.id == journal_id)
        .and_then(|j| j.auto_key.as_deref())
        .and_then(|hex_key| {
            let mut buf = zeroize::Zeroizing::new([0u8; 32]);
            hex::decode_to_slice(hex_key, buf.as_mut())
                .ok()
                .map(|()| buf)
        });
    Ok(Some((attempt, key)))
}

/// Atomically persists both the new `auto_key` and its [`PendingLocalCreation`] marker.
///
/// Rejects missing/ambiguous journal IDs, mismatched registered paths, pre-existing local keys,
/// or an already-pending creation attempt for the same journal.
pub fn begin_local_creation(
    app_data_dir: &Path,
    journal_id: &str,
    db_path: &Path,
    auto_key_hex: &str,
    attempt: PendingLocalCreation,
) -> Result<(), String> {
    if attempt.journal_id != journal_id {
        return Err("Pending creation attempt does not match journal ID".to_string());
    }
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        if config
            .pending_local_creations
            .iter()
            .any(|p| p.journal_id == journal_id)
        {
            return Err("A local journal creation is already pending".to_string());
        }
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let j = find_unique_journal_mut(journals, journal_id)?;
        let (registered_db, _) = registered_paths(j)?;
        if registered_db != db_path {
            return Err("Journal path mismatch in configuration".to_string());
        }
        if j.auto_key.is_some() {
            return Err("This journal already has a local key".to_string());
        }
        j.auto_key = Some(auto_key_hex.to_string());
        config.pending_local_creations.push(attempt);
        Ok((true, ()))
    })
}

/// Retires the [`PendingLocalCreation`] marker for `attempt_id` while retaining `auto_key`.
pub fn finish_local_creation(
    app_data_dir: &Path,
    journal_id: &str,
    attempt_id: &str,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let before = config.pending_local_creations.len();
        config
            .pending_local_creations
            .retain(|p| !(p.journal_id == journal_id && p.attempt_id == attempt_id));
        Ok((config.pending_local_creations.len() != before, ()))
    })
}

/// Rolls back ONLY the owned `attempt_id`: removes its marker and clears `auto_key` if and
/// only if `attempt_id` is still the active pending attempt for `journal_id` AND (when
/// `expected_auto_key_hex` is provided) the stored `auto_key` still matches that attempt's key.
pub fn abort_local_creation(
    app_data_dir: &Path,
    journal_id: &str,
    attempt_id: &str,
    expected_auto_key_hex: Option<&str>,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let Some(pos) = config
            .pending_local_creations
            .iter()
            .position(|p| p.journal_id == journal_id && p.attempt_id == attempt_id)
        else {
            return Ok((false, ()));
        };
        config.pending_local_creations.remove(pos);
        if let Some(journals) = config.journals.as_mut() {
            if let Ok(j) = find_unique_journal_mut(journals, journal_id) {
                let key_matches = match expected_auto_key_hex {
                    Some(expected) => j.auto_key.as_deref() == Some(expected),
                    None => true,
                };
                if key_matches {
                    j.auto_key = None;
                }
            }
        }
        Ok((true, ()))
    })
}

/// Atomically updates a registered journal's directory and backup folder AND persists a
/// [`PendingJournalMove`] marker in one `config.json` transaction.
pub fn commit_journal_move(
    app_data_dir: &Path,
    journal_id: &str,
    new_dir: &str,
    backups_folder: Option<String>,
    pending: PendingJournalMove,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let journals = config.journals.as_mut().ok_or("Journal not found")?;
        let idx = find_unique_journal_index(journals, journal_id)?;
        let mut entry = journals.remove(idx);
        entry.path = new_dir.to_string();
        entry.backups_folder = backups_folder;
        assign_backup_folder(&mut entry, journals, false)?;
        journals.insert(idx, entry);
        config.active_journal_id = Some(journal_id.to_string());
        config.diary_dir = Some(new_dir.to_string());
        config
            .pending_journal_moves
            .retain(|m| m.journal_id != journal_id);
        config.pending_journal_moves.push(pending);
        Ok((true, ()))
    })
}

/// Restores a journal's registered directory back to `old_dir` and retires `move_id` if and
/// only if `move_id` is still the active [`PendingJournalMove`] for `journal_id`.
pub fn rollback_journal_move(
    app_data_dir: &Path,
    journal_id: &str,
    move_id: &str,
    old_dir: &str,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let Some(pos) = config
            .pending_journal_moves
            .iter()
            .position(|m| m.journal_id == journal_id && m.move_id == move_id)
        else {
            return Ok((false, ()));
        };
        config.pending_journal_moves.remove(pos);
        if let Some(journals) = config.journals.as_mut() {
            if let Ok(idx) = find_unique_journal_index(journals, journal_id) {
                let mut entry = journals.remove(idx);
                entry.path = old_dir.to_string();
                assign_backup_folder(&mut entry, journals, false)?;
                journals.insert(idx, entry);
                if config.active_journal_id.as_deref() == Some(journal_id) {
                    config.diary_dir = Some(old_dir.to_string());
                }
            }
        }
        Ok((true, ()))
    })
}

/// Returns any pending journal move marker for `journal_id`.
pub fn pending_journal_move(
    app_data_dir: &Path,
    journal_id: &str,
) -> Result<Option<PendingJournalMove>, String> {
    let lock = config_lock(app_data_dir);
    let _guard = lock
        .lock()
        .map_err(|_| "Configuration lock failed".to_string())?;
    let path = app_data_dir.join(CONFIG_FILE);
    let cfg = match std::fs::read(&path) {
        Ok(bytes) => {
            let raw = zeroize::Zeroizing::new(bytes);
            let parsed: AppConfig =
                serde_json::from_slice(&raw).map_err(|_| ERR_CONFIG_READ.to_string())?;
            StrictConfig(parsed)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ERR_CONFIG_READ.to_string()),
    };
    Ok(cfg
        .0
        .pending_journal_moves
        .iter()
        .find(|m| m.journal_id == journal_id)
        .cloned())
}

/// Retires the [`PendingJournalMove`] marker for `(journal_id, move_id)`.
pub fn finish_journal_move(
    app_data_dir: &Path,
    journal_id: &str,
    move_id: &str,
) -> Result<(), String> {
    update_config(app_data_dir, MissingConfig::RequireExisting, |config| {
        let before = config.pending_journal_moves.len();
        config
            .pending_journal_moves
            .retain(|m| !(m.journal_id == journal_id && m.move_id == move_id));
        Ok((config.pending_journal_moves.len() != before, ()))
    })
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests;
