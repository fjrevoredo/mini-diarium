use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub(crate) mod win_atomic;

const CONFIG_FILE: &str = "config.json";
const MAX_TEMP_ATTEMPTS: usize = 16;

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

#[derive(Debug, Default, Serialize, Deserialize)]
struct AppConfig {
    diary_dir: Option<String>,
    journals: Option<Vec<JournalConfig>>,
    active_journal_id: Option<String>,
}

/// Generates a random 16-char hex string for use as a journal ID.
pub fn generate_journal_id() -> String {
    let bytes: [u8; 8] = rand::random();
    hex::encode(bytes)
}

fn load_config(app_data_dir: &Path) -> AppConfig {
    std::fs::read_to_string(app_data_dir.join(CONFIG_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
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
    let mut config = load_config(app_data_dir);
    config.diary_dir = Some(
        diary_dir
            .to_str()
            .ok_or("Path is not valid UTF-8")?
            .to_string(),
    );
    save_config(app_data_dir, &config)
}

/// Loads the list of configured journals.
///
/// - If `journals` is present in config, returns it as-is.
/// - If `journals` is absent but `diary_dir` exists (legacy), auto-migrates by creating
///   a single journal named "My Journal" and persists the migration.
/// - If neither exists (fresh install), returns an empty vec.
pub fn load_journals(app_data_dir: &Path) -> Vec<JournalConfig> {
    let mut config = load_config(app_data_dir);

    if let Some(journals) = config.journals {
        return journals;
    }

    // Legacy migration: diary_dir set but no journals array
    if let Some(ref dir) = config.diary_dir {
        let path = PathBuf::from(dir);
        if path.is_absolute() {
            let id = generate_journal_id();
            let journal = JournalConfig {
                backups_folder: None,
                user_backups_dir: None,
                user_backups_enabled: None,
                id: id.clone(),
                name: "My Journal".to_string(),
                path: dir.clone(),
                auto_key: None,
                db_filename: None,
                require_all_auth: None,
            };
            let journals = vec![journal];
            config.journals = Some(journals.clone());
            config.active_journal_id = Some(id);
            let _ = save_config(app_data_dir, &config);
            return journals;
        }
    }

    Vec::new()
}

/// Persists the full journal list and active journal id.
/// Also updates `diary_dir` to match the active journal's path for downgrade compat.
pub fn save_journals(
    app_data_dir: &Path,
    journals: &[JournalConfig],
    active_id: &str,
) -> Result<(), String> {
    let mut config = load_config(app_data_dir);
    config.journals = Some(journals.to_vec());
    config.active_journal_id = Some(active_id.to_string());

    // Keep diary_dir in sync with active journal for backward compat
    if let Some(active) = journals.iter().find(|j| j.id == active_id) {
        config.diary_dir = Some(active.path.clone());
    }

    save_config(app_data_dir, &config)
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
    let mut cfg = read_strict_config(dir)?;
    let j = cfg
        .0
        .journals
        .iter_mut()
        .flatten()
        .find(|j| j.id == id)
        .ok_or("Journal not found")?;
    j.user_backups_enabled = Some(enabled);
    save_config(dir, &cfg.0)
}

/// Saves the folder for the user backups of journal `id`, or clears it with `None`.
///
/// `folder` is stored as given: the user must recognize the path later. On a return to the
/// default store the default component is assigned again, because another journal in the same
/// folder can have taken it in the meantime. The other journals are compared by their
/// registered default location.
pub fn set_user_backups_dir(dir: &Path, id: &str, folder: Option<&Path>) -> Result<(), String> {
    let mut cfg = read_strict_config(dir)?;
    let journals = cfg.0.journals.get_or_insert_with(Vec::new);
    let index = journals
        .iter()
        .position(|j| j.id == id)
        .ok_or("Journal not found")?;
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
    save_config(dir, &cfg.0)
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
    if !dir
        .join(CONFIG_FILE)
        .try_exists()
        .map_err(|_| "Could not read the journal configuration")?
    {
        return Ok(vec![]);
    }
    Ok(read_strict_config(dir)?.journals().to_vec())
}

pub fn repair_backup_folders(dir: &Path) -> Result<(), String> {
    let mut journals = strict_journals(dir)?;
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
    if changed {
        save_journals(
            dir,
            &journals,
            &load_active_journal_id(dir).unwrap_or_default(),
        )?;
    }
    Ok(())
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
    const ERR: &str = "Could not read the journal configuration";
    // Bytes, not `String`: invalid UTF-8 then fails inside `from_slice` while the buffer is
    // already owned by the zeroizing wrapper.
    let raw =
        zeroize::Zeroizing::new(std::fs::read(app_data_dir.join(CONFIG_FILE)).map_err(|_| ERR)?);
    let config: AppConfig = serde_json::from_slice(&raw).map_err(|_| ERR)?;
    Ok(StrictConfig(config))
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
pub fn save_active_journal_id(app_data_dir: &Path, id: &str) -> Result<(), String> {
    let mut config = load_config(app_data_dir);
    config.active_journal_id = Some(id.to_string());

    // Keep diary_dir in sync
    if let Some(journals) = &config.journals {
        if let Some(active) = journals.iter().find(|j| j.id == id) {
            config.diary_dir = Some(active.path.clone());
        }
    }

    save_config(app_data_dir, &config)
}

/// Saves the auto_key hex for a specific journal. Pass `None` to clear it.
pub fn save_journal_auto_key(
    app_data_dir: &Path,
    journal_id: &str,
    auto_key_hex: Option<&str>,
) -> Result<(), String> {
    let mut config = load_config(app_data_dir);
    if let Some(journals) = config.journals.as_mut() {
        if let Some(j) = journals.iter_mut().find(|j| j.id == journal_id) {
            j.auto_key = auto_key_hex.map(|s| s.to_string());
        }
    }
    save_config(app_data_dir, &config)
}

/// Sets or clears the `require_all_auth` flag for a specific journal.
/// Pass `enabled = true` to require all auth methods; `false` clears the flag.
pub fn set_journal_require_all_auth(
    app_data_dir: &Path,
    journal_id: &str,
    enabled: bool,
) -> Result<(), String> {
    let mut config = load_config(app_data_dir);
    if let Some(journals) = config.journals.as_mut() {
        if let Some(j) = journals.iter_mut().find(|j| j.id == journal_id) {
            j.require_all_auth = if enabled { Some(true) } else { None };
        }
    }
    save_config(app_data_dir, &config)
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests;
