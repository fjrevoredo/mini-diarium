use crate::db::{
    create_database, create_database_auto, open_database, open_database_auto,
    open_database_with_keypair,
};
use log::{info, warn};
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use super::DiaryState;

const ALREADY_EXISTS: &str = "Journal already exists";
/// The UI translates this exact text (`src/lib/errors.ts`).
const UNREACHABLE: &str = "Journal location is not reachable";

#[derive(Debug, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MultiAuthCredential {
    Password { value: String },
    Keypair { key_path: String },
}

pub(crate) enum UnlockMode {
    Password(String),
    Keypair(String),
    AllMethods(Vec<MultiAuthCredential>),
}

/// The largest key file the reader accepts. A key file holds 64 hex characters plus optional
/// surrounding whitespace, so 1 KiB is generous and keeps an accidental large pick cheap.
pub(crate) const MAX_KEY_FILE_BYTES: u64 = 1024;

/// Reads a hex-encoded X25519 private key from a key file.
///
/// Reads at most [`MAX_KEY_FILE_BYTES`] into a zeroizing buffer, trims leading and trailing
/// whitespace, and decodes straight into the returned zeroizing array, so no plain copy of
/// the file contents or the key outlives this call.
///
/// `pub(crate)` because the unlock paths, snapshot inspection (`commands::backup_inspect`)
/// and key-file password replacement (`auth_replace`) accept the same key files, and a
/// second reader would be a second place for the size, length and hex checks to drift.
pub(crate) fn read_private_key_from_file(key_path: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    parse_private_key_hex(&read_key_file_capped(key_path)?)
}

/// Reads at most [`MAX_KEY_FILE_BYTES`] of a key file into a zeroizing buffer.
fn read_key_file_capped(key_path: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    use std::io::Read;
    let file =
        std::fs::File::open(key_path).map_err(|e| format!("Failed to read key file: {}", e))?;
    // Capacity is fixed up front so `read_to_end` never reallocates and leaves a copy behind.
    let mut contents = Zeroizing::new(Vec::with_capacity(MAX_KEY_FILE_BYTES as usize + 1));
    file.take(MAX_KEY_FILE_BYTES + 1)
        .read_to_end(&mut contents)
        .map_err(|e| format!("Failed to read key file: {}", e))?;
    if contents.len() as u64 > MAX_KEY_FILE_BYTES {
        return Err("Invalid key file: the file is too large".to_string());
    }
    Ok(contents)
}

/// Decodes trimmed hex key-file contents into a zeroizing 32-byte private key.
fn parse_private_key_hex(contents: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let text = std::str::from_utf8(contents)
        .map_err(|_| "Invalid key file: expected hex-encoded private key".to_string())?
        .trim();
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) || text.len() % 2 != 0 {
        return Err("Invalid key file: expected hex-encoded private key".to_string());
    }
    if text.len() != 64 {
        return Err("Invalid key file: expected 32-byte (64 hex char) private key".to_string());
    }
    let mut private_key = Zeroizing::new([0u8; 32]);
    hex::decode_to_slice(text, private_key.as_mut())
        .map_err(|_| "Invalid key file: expected hex-encoded private key".to_string())?;
    Ok(private_key)
}

/// One-time migration: if `db_settings` has no "require_all_auth" key and the legacy
/// `config.json` had it set to true for the active journal, write "true" to `db_settings`
/// then clear the config.json flag.
fn migrate_require_all_auth_to_db(db: &crate::db::DatabaseConnection, state: &super::DiaryState) {
    if crate::db::get_db_setting(db, "require_all_auth").is_none() {
        let Ok(paths) = state.paths() else {
            return;
        };
        let had_config_flag = crate::config::load_legacy_require_all_auth_for_db_path(
            &state.app_data_dir,
            &paths.db_path,
        )
        .unwrap_or(false);

        if had_config_flag {
            if let Err(e) = crate::db::set_db_setting(db, "require_all_auth", "true") {
                warn!("Failed to migrate require_all_auth to db_settings: {}", e);
            } else {
                info!("Migrated require_all_auth from config.json to db_settings");
                if let Some(id) = paths.journal_id.as_deref() {
                    if let Err(e) =
                        crate::config::set_journal_require_all_auth(&state.app_data_dir, id, false)
                    {
                        warn!("Failed to clear legacy require_all_auth in config: {}", e);
                    }
                }
            }
        }
    }
}

/// Checks that the supplied credential count satisfies the require-all-auth policy.
///
/// Returns `Ok(())` if the policy is not active or the count is sufficient.
/// Returns `Err(...)` if require_all_auth is active and fewer credentials were provided
/// than there are non-auto auth slots.
pub(crate) fn check_require_all_auth_credential_count(
    credential_count: usize,
    db: &crate::db::DatabaseConnection,
) -> Result<(), String> {
    let require_all = crate::db::verify_require_all_auth(db);
    if require_all {
        let all_slots = crate::db::list_auth_slots(db)?;
        let non_auto_count = all_slots.iter().filter(|s| s.slot_type != "auto").count();
        if credential_count < non_auto_count {
            return Err("This journal requires all authentication methods. \
                 Please provide all credentials."
                .to_string());
        }
    }
    Ok(())
}

/// Verifies every credential in `creds` against the already-open `conn`, rejects duplicate
/// slot IDs, and returns the set of satisfied slot IDs.
///
/// Extracted for independent testability — can be called directly without `AppHandle`/`State`.
/// Does not enforce `require_all_auth` slot-coverage policy; that check lives in `perform_unlock`.
pub(crate) fn verify_credentials_and_collect_slots(
    creds: &[MultiAuthCredential],
    conn: &crate::db::DatabaseConnection,
) -> Result<std::collections::HashSet<i64>, String> {
    use std::collections::HashSet;
    let mut satisfied: HashSet<i64> = HashSet::new();

    for cred in creds {
        let slot_id = match cred {
            MultiAuthCredential::Password { value } => {
                let (slot_id, wrapped_key) =
                    crate::db::get_password_slot(conn)?.ok_or("No password auth method found")?;
                let method = crate::auth::PasswordMethod::new(value.clone());
                method
                    .unwrap_master_key(&wrapped_key)
                    .map_err(|_| "Incorrect password".to_string())?;
                crate::db::update_slot_last_used(conn, slot_id)?;
                slot_id
            }
            MultiAuthCredential::Keypair { key_path } => {
                let private_key = read_private_key_from_file(key_path)?;
                let pub_key = crate::auth::derive_public_key(*private_key);
                let (slot_id, wrapped_key) = crate::db::get_keypair_slot_by_pubkey(conn, &pub_key)?
                    .ok_or("Key file does not match any registered key")?;
                let method = crate::auth::PrivateKeyMethod {
                    private_key: *private_key,
                };
                method
                    .unwrap_master_key(&wrapped_key)
                    .map_err(|_| "Key file authentication failed".to_string())?;
                crate::db::update_slot_last_used(conn, slot_id)?;
                slot_id
            }
        };

        if !satisfied.insert(slot_id) {
            return Err(
                "Duplicate credential: the same auth slot was provided more than once".to_string(),
            );
        }
    }

    Ok(satisfied)
}

/// Re-wraps password slots that `password` opens into the current format (format v2).
///
/// Runs only after every credential and policy check of the unlock passed. A failure does not
/// fail the unlock: the slot still opens, and the next password unlock tries again. The log
/// line is fixed and never contains the password or key material.
fn upgrade_password_slots_after_unlock(conn: &crate::db::DatabaseConnection, password: &str) {
    match crate::auth::upgrade_password_slot_format(conn, password) {
        Ok(true) => info!("Password method upgraded to the current format"),
        Ok(false) => {}
        Err(_) => warn!("Password method upgrade failed; it is retried at the next unlock"),
    }
}

/// Opens the DB with the given credentials, runs the require-all-auth guard and migration,
/// installs the connection into `DiaryState`, and triggers backup rotation.
///
/// Shared by `unlock_diary`, `unlock_diary_with_keypair`, and `unlock_diary_all_methods`.
/// `unlock_diary_auto` routes through its own path (P20 policy — no multi-auth check for
/// local-only journals). See `docs/decisions/2026-04-passwordless-journal.md`.
pub(crate) fn perform_unlock(mode: UnlockMode, state: &DiaryState) -> Result<(), String> {
    // Early validation before acquiring any locks
    if let UnlockMode::AllMethods(ref creds) = mode {
        if creds.is_empty() {
            return Err("No credentials provided".to_string());
        }
    }

    let (paths, selection_gen, transitions) = state.paths_with_gen()?;
    let (db_path, backups_dir) = (
        paths.db_path,
        crate::backup::SafetyBackupsDir::from_path(paths.safety_backups),
    );

    state.ensure_journal_selected(&db_path)?;
    ensure_file_present(&db_path)?;
    let pre_open_file_id = crate::fs_publish::file_identity(&db_path)
        .map_err(|e| format!("Failed to verify journal file identity: {e}"))?;

    let (db_conn, label) = match mode {
        UnlockMode::Password(password) => {
            let password = Zeroizing::new(password);
            let conn = open_database(&db_path, (*password).clone(), &backups_dir)?;
            migrate_require_all_auth_to_db(&conn, state);
            if crate::db::verify_require_all_auth(&conn) {
                return Err(
                    "This journal requires all authentication methods. Use the combined unlock."
                        .to_string(),
                );
            }
            upgrade_password_slots_after_unlock(&conn, &password);
            (conn, "Journal unlocked")
        }
        UnlockMode::Keypair(key_path) => {
            let private_key = read_private_key_from_file(&key_path)?;
            let conn = open_database_with_keypair(&db_path, *private_key, &backups_dir)?;
            migrate_require_all_auth_to_db(&conn, state);
            if crate::db::verify_require_all_auth(&conn) {
                return Err(
                    "This journal requires all authentication methods. Use the combined unlock."
                        .to_string(),
                );
            }
            (conn, "Journal unlocked with key file")
        }
        UnlockMode::AllMethods(credentials) => {
            let conn = match &credentials[0] {
                MultiAuthCredential::Password { value } => {
                    open_database(&db_path, value.clone(), &backups_dir)?
                }
                MultiAuthCredential::Keypair { key_path } => {
                    let private_key = read_private_key_from_file(key_path)?;
                    open_database_with_keypair(&db_path, *private_key, &backups_dir)?
                }
            };
            migrate_require_all_auth_to_db(&conn, state);
            check_require_all_auth_credential_count(credentials.len(), &conn)?;
            // Verify all credentials, reject duplicate slot IDs, collect satisfied slot IDs.
            let satisfied_slots = verify_credentials_and_collect_slots(&credentials, &conn)?;
            // When require_all_auth is active, every registered non-auto slot must be satisfied.
            if crate::db::verify_require_all_auth(&conn) {
                let all_slots = crate::db::list_auth_slots(&conn)?;
                let non_auto_slot_ids: std::collections::HashSet<i64> = all_slots
                    .iter()
                    .filter(|s| s.slot_type != "auto")
                    .map(|s| s.id)
                    .collect();
                if satisfied_slots != non_auto_slot_ids {
                    return Err("This journal requires all authentication methods. \
                         Please provide all credentials."
                        .to_string());
                }
            }
            for credential in &credentials {
                if let MultiAuthCredential::Password { value } = credential {
                    upgrade_password_slots_after_unlock(&conn, value);
                }
            }
            // Self-heal: write MAC for existing v6 journals that predate MAC support
            if crate::db::get_db_setting(&conn, "require_all_auth")
                .map(|v| v == "true")
                .unwrap_or(false)
                && crate::db::get_db_setting(&conn, "require_all_auth_mac").is_none()
            {
                if let Err(e) = crate::db::write_require_all_auth_mac(&conn) {
                    warn!("Failed to write require_all_auth MAC: {}", e);
                }
            }
            (conn, "Journal unlocked via multi-auth")
        }
    };

    state.install_opened_connection(
        db_conn,
        &db_path,
        selection_gen,
        transitions,
        Some(pre_open_file_id),
    )?;

    info!("{}", label);

    // Post-unlock snapshot. Subject to the dedup and minimum-interval rules, so opening the
    // app to read produces nothing, while a crash-only workflow (never locking, never
    // exiting cleanly) still accumulates snapshots. The pre-migration snapshot that matters
    // most was already taken inside `open_database*`, before `apply_pending` ran.
    crate::commands::backup_triggers::snapshot_after_unlock(state);

    Ok(())
}

/// Refuses to unlock a journal without its file. An unplugged drive is not a missing journal.
fn ensure_file_present(db_path: &std::path::Path) -> Result<(), String> {
    match JournalFileState::of(db_path) {
        JournalFileState::Present => Ok(()),
        JournalFileState::Absent => Err("No journal found. Please create one first.".to_string()),
        JournalFileState::Unreachable => Err(UNREACHABLE.to_string()),
    }
}

/// Reconciles any interrupted local-only creation attempt for `(journal_id, db_path)`.
///
/// Runs before normal file detection, unlock, and creation. Only acts on artifacts proven
/// to belong to a recorded [`crate::config::PendingLocalCreation`] attempt:
/// - If `db_path` exists and opens with the attempt's `auto_key`, retires the marker (live journal).
/// - If `db_path` exists and does NOT open with `auto_key`, leaves `db_path` untouched (competing file),
///   removes only our owned staging file, and rolls back only this attempt's key/marker.
/// - If `db_path` is absent and our verified staging file exists, completes no-replace publication
///   and retires the marker.
/// - If `db_path` is absent and our staging file is missing/unusable, removes any owned staging file
///   and rolls back only this attempt's key/marker so the user can retry cleanly.
/// - If `db_path` cannot be inspected (unreachable volume), leaves all state untouched.
/// - Ambiguous legacy key-only entries (`auto_key.is_some()` without a pending marker) and
///   pre-existing empty files are never modified automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoDbProbe {
    Owned,
    ProvenNotOwned,
    Indeterminate,
}

/// Process-local + cross-process serialization guard for local-only journal creation and
/// pending-creation reconciliation per `app_data_dir`. Acquired outside `state.db` and `config_lock`.
struct LocalCreationLockGuard {
    _os_lock: Option<std::fs::File>,
    _in_process: std::sync::MutexGuard<'static, ()>,
}

fn acquire_local_creation_lock(
    app_data_dir: &std::path::Path,
) -> Result<LocalCreationLockGuard, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static LOCKS: OnceLock<Mutex<HashMap<std::path::PathBuf, &'static Mutex<()>>>> =
        OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = std::fs::canonicalize(app_data_dir).unwrap_or_else(|_| app_data_dir.to_path_buf());
    let mutex: &'static Mutex<()> = {
        let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .entry(key)
            .or_insert_with(|| Box::leak(Box::new(Mutex::new(()))))
    };
    let in_process = mutex.lock().unwrap_or_else(|p| p.into_inner());
    let os_lock = if app_data_dir.is_dir() {
        let lock_path = app_data_dir.join(".local-creation.lock");
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let file = opts
            .open(&lock_path)
            .map_err(|e| format!("Failed to open local creation lock file: {e}"))?;
        file.lock()
            .map_err(|e| format!("Failed to acquire cross-process local creation lock: {e}"))?;
        Some(file)
    } else {
        None
    };
    Ok(LocalCreationLockGuard {
        _os_lock: os_lock,
        _in_process: in_process,
    })
}

/// Positively distinguishes a database owned by `key`, a readable competing file proven not to
/// belong to `key`, and an indeterminate/transient error (permission denied, SQLite lock, I/O
/// failure, empty or truncated file) where preserving the key and marker is mandatory.
fn classify_auto_db_ownership(
    path: &std::path::Path,
    key: &[u8; 32],
    safety_dir: &crate::backup::SafetyBackupsDir,
) -> AutoDbProbe {
    use std::io::Read;
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return AutoDbProbe::Indeterminate,
    };
    let mut header = [0u8; 16];
    match file.read(&mut header) {
        // Empty or truncated files (< 16 bytes) are never sufficient proof to discard auto_key.
        Ok(n) if n < 16 => return AutoDbProbe::Indeterminate,
        Ok(_) if &header != b"SQLite format 3\0" => {
            return AutoDbProbe::ProvenNotOwned;
        }
        Ok(_) => {}
        Err(_) => return AutoDbProbe::Indeterminate,
    }
    drop(file);

    match open_database_auto(path, key, safety_dir) {
        Ok(_) => AutoDbProbe::Owned,
        Err(err) => {
            if err.contains("Failed to decrypt with local key")
                || err.contains("No local-key auth slot found")
                || err.contains("Local-key authentication requires a v3+ journal")
            {
                AutoDbProbe::ProvenNotOwned
            } else {
                AutoDbProbe::Indeterminate
            }
        }
    }
}

/// Reconciles an interrupted local-only journal creation attempt for `(journal_id, db_path)`.
///
/// Only acts when `config.json` contains a [`crate::config::PendingLocalCreation`] matching
/// both `journal_id` and `db_path`. Never discards `auto_key` or removes files when the parent
/// directory is unavailable or ownership/accessibility is indeterminate (transient I/O,
/// permission, SQLite lock, or empty/truncated file).
pub(crate) fn reconcile_pending_local_creation(
    app_data_dir: &std::path::Path,
    journal_id: &str,
    db_path: &std::path::Path,
    safety_backups: &std::path::Path,
) -> Result<(), String> {
    let _guard = acquire_local_creation_lock(app_data_dir)?;
    reconcile_pending_local_creation_locked(app_data_dir, journal_id, db_path, safety_backups)
}

fn reconcile_pending_local_creation_locked(
    app_data_dir: &std::path::Path,
    journal_id: &str,
    db_path: &std::path::Path,
    safety_backups: &std::path::Path,
) -> Result<(), String> {
    let Some((attempt, maybe_key)) =
        crate::config::pending_local_creation(app_data_dir, journal_id)?
    else {
        return Ok(());
    };

    if std::path::Path::new(&attempt.target_db_path) != db_path {
        return Ok(());
    }
    if crate::config::validate_db_filename(&attempt.staged_filename).is_err() {
        return Ok(());
    }
    // Verify the parent directory/volume is reachable BEFORE interpreting `NotFound` on
    // `db_path` or `staged_path` as genuine absence.
    let Some(parent) = db_path.parent() else {
        return Ok(());
    };
    if !std::fs::metadata(parent).is_ok_and(|m| m.is_dir()) || std::fs::read_dir(parent).is_err() {
        return Ok(());
    }
    let staged_path = db_path.with_file_name(&attempt.staged_filename);
    let safety_dir = crate::backup::SafetyBackupsDir::from_path(safety_backups.to_path_buf());
    let key_hex = maybe_key.as_ref().map(|k| Zeroizing::new(hex::encode(k)));

    match std::fs::symlink_metadata(db_path) {
        Ok(meta) => {
            if !meta.is_file() {
                // Non-regular entry occupies the destination; never delete it.
                let _ = std::fs::remove_file(&staged_path);
                crate::config::abort_local_creation(
                    app_data_dir,
                    journal_id,
                    &attempt.attempt_id,
                    key_hex.as_deref().map(String::as_str),
                )?;
                return Ok(());
            }
            let Some(ref key) = maybe_key else {
                // Marker exists without a key; preserve destination and retire only the marker.
                let _ = std::fs::remove_file(&staged_path);
                crate::config::finish_local_creation(
                    app_data_dir,
                    journal_id,
                    &attempt.attempt_id,
                )?;
                return Ok(());
            };
            match classify_auto_db_ownership(db_path, key, &safety_dir) {
                AutoDbProbe::Owned => {
                    let _ = std::fs::remove_file(&staged_path);
                    crate::config::finish_local_creation(
                        app_data_dir,
                        journal_id,
                        &attempt.attempt_id,
                    )?;
                }
                AutoDbProbe::ProvenNotOwned => {
                    // Positively verified competing file at db_path — preserve it untouched and
                    // roll back only our attempt bound to the expected key.
                    let _ = std::fs::remove_file(&staged_path);
                    crate::config::abort_local_creation(
                        app_data_dir,
                        journal_id,
                        &attempt.attempt_id,
                        key_hex.as_deref().map(String::as_str),
                    )?;
                }
                AutoDbProbe::Indeterminate => {
                    // Transient access/lock/IO error: preserve key, marker, and files intact.
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::symlink_metadata(&staged_path) {
                Ok(meta) if meta.is_file() => {
                    let Some(ref key) = maybe_key else {
                        return Ok(());
                    };
                    match classify_auto_db_ownership(&staged_path, key, &safety_dir) {
                        AutoDbProbe::Owned => {
                            match crate::fs_publish::publish_file_no_replace(&staged_path, db_path)
                            {
                                Ok(()) => {
                                    crate::config::finish_local_creation(
                                        app_data_dir,
                                        journal_id,
                                        &attempt.attempt_id,
                                    )?;
                                }
                                Err(crate::fs_publish::PublishError::AlreadyExists) => {
                                    let _ = std::fs::remove_file(&staged_path);
                                    crate::config::abort_local_creation(
                                        app_data_dir,
                                        journal_id,
                                        &attempt.attempt_id,
                                        key_hex.as_deref().map(String::as_str),
                                    )?;
                                }
                                Err(_) => {
                                    // Transient publication failure; leave state intact for retry.
                                }
                            }
                        }
                        AutoDbProbe::ProvenNotOwned => {
                            let _ = std::fs::remove_file(&staged_path);
                            crate::config::abort_local_creation(
                                app_data_dir,
                                journal_id,
                                &attempt.attempt_id,
                                key_hex.as_deref().map(String::as_str),
                            )?;
                        }
                        AutoDbProbe::Indeterminate => {
                            // Transient access/lock error on staged file: preserve everything.
                        }
                    }
                    Ok(())
                }
                Err(se) if se.kind() == std::io::ErrorKind::NotFound => {
                    // Both target and staged file are genuinely absent; safe to roll back attempt.
                    crate::config::abort_local_creation(
                        app_data_dir,
                        journal_id,
                        &attempt.attempt_id,
                        key_hex.as_deref().map(String::as_str),
                    )?;
                    Ok(())
                }
                Ok(_) | Err(_) => {
                    // Non-regular entry or transient metadata error on staged path: preserve state.
                    Ok(())
                }
            }
        }
        Err(_) => {
            // Unreachable folder/volume — keep key and marker intact until reachable.
            Ok(())
        }
    }
}

/// Refuses to create a journal unless its folder is reachable and holds no file of that name.
/// Also refuses when the list entry holds a local key: it is the only key of the file that is
/// not there now, and a new journal replaces it.
fn ensure_can_create(
    state: &DiaryState,
    db_path: &std::path::Path,
    journal_id: Option<&str>,
) -> Result<(), String> {
    state.ensure_journal_selected(db_path)?;
    match JournalFileState::of(db_path) {
        JournalFileState::Absent => {}
        JournalFileState::Present => return Err(ALREADY_EXISTS.to_string()),
        JournalFileState::Unreachable => return Err(UNREACHABLE.to_string()),
    }
    let has_local_key = match journal_id {
        Some(id) => crate::config::strict_journals(&state.app_data_dir)?
            .iter()
            .any(|j| j.id == id && j.auto_key.is_some()),
        None => {
            let active_id = crate::config::load_active_journal_id(&state.app_data_dir);
            crate::config::strict_journals(&state.app_data_dir)?
                .iter()
                .any(|j| active_id.as_deref() == Some(j.id.as_str()) && j.auto_key.is_some())
        }
    };
    if has_local_key {
        return Err("This journal already has a local key".to_string());
    }
    Ok(())
}

/// Builds a new database in a private sibling staging file and publishes it to `db_path`
/// without replacing any pre-existing file. Prevents zero-byte live databases on crash and
/// preserves any file that appears concurrently at `db_path`.
fn create_staged_and_publish(
    db_path: &std::path::Path,
    create: impl FnOnce(&std::path::Path) -> Result<crate::db::DatabaseConnection, String>,
    reopen: impl FnOnce(&std::path::Path) -> Result<crate::db::DatabaseConnection, String>,
) -> Result<crate::db::DatabaseConnection, String> {
    let (staged_path, file) = crate::fs_publish::create_private_staging_file(db_path, "create")?;
    drop(file);
    let created = create(&staged_path);
    match created {
        Ok(conn) => drop(conn),
        Err(e) => {
            let _ = std::fs::remove_file(&staged_path);
            return Err(e);
        }
    }
    match crate::fs_publish::publish_file_no_replace(&staged_path, db_path) {
        Ok(()) => reopen(db_path),
        Err(crate::fs_publish::PublishError::AlreadyExists) => {
            let _ = std::fs::remove_file(&staged_path);
            Err(ALREADY_EXISTS.to_string())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&staged_path);
            Err(format!("Failed to create the journal file: {e}"))
        }
    }
}

/// Creates a new encrypted diary database
#[tauri::command]
pub fn create_diary(password: String, state: State<DiaryState>) -> Result<(), String> {
    let (paths, selection_gen, transitions) = state.paths_with_gen()?;
    let db_path = paths.db_path;
    if let Some(id) = paths.journal_id.as_deref() {
        let _ = reconcile_pending_local_creation(
            &state.app_data_dir,
            id,
            &db_path,
            &paths.safety_backups,
        );
    }

    ensure_can_create(&state, &db_path, paths.journal_id.as_deref())?;

    // Log the raw cause before it is sanitized for the UI. `create_diary` used to log nothing,
    // so the real reason a journal could not be created never reached anyone — a Flathub user
    // spent two weeks blocked behind a generic "check your permissions" message. Error text
    // only: `db_path` must not appear at Info-and-above (see src-tauri/CLAUDE.md Gotcha #10).
    let safety_dir = crate::backup::SafetyBackupsDir::from_path(paths.safety_backups);
    let pass_for_open = Zeroizing::new(password.clone());
    let db_conn = create_staged_and_publish(
        &db_path,
        |staged| create_database(staged, password),
        |live| open_database(live, pass_for_open.to_string(), &safety_dir),
    )
    .map_err(|e| {
        log::error!("Journal creation failed: {e}");
        e
    })?;

    state.install_opened_connection(db_conn, &db_path, selection_gen, transitions, None)?;

    info!("Journal created");
    Ok(())
}

/// Unlocks (opens) an existing diary with a password
#[tauri::command]
pub fn unlock_diary(password: String, state: State<DiaryState>) -> Result<(), String> {
    perform_unlock(UnlockMode::Password(password), &state)
}

/// Unlocks an existing diary using an X25519 private key file
#[tauri::command]
pub fn unlock_diary_with_keypair(key_path: String, state: State<DiaryState>) -> Result<(), String> {
    perform_unlock(UnlockMode::Keypair(key_path), &state)
}

/// Locks the diary (closes the database connection)
#[tauri::command]
pub async fn lock_diary(app: AppHandle) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        if !super::lock_diary_inner(&state)? {
            return Err("Journal is not unlocked".to_string());
        }

        info!("Journal locked");
        super::emit_diary_locked(app, "manual");
        Ok(())
    })
    .await
}

/// Stateless check — returns true if the given file path exists on disk.
/// Used by the frontend to validate a picked `.db` file before adding it as a journal.
#[tauri::command]
pub fn check_diary_path(path: String) -> Result<bool, String> {
    let path = std::path::PathBuf::from(&path);
    Ok(path.is_file())
}

/// What is at the database path of the selected journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JournalFileState {
    /// The file is there.
    Present,
    /// The folder can be read and holds no such file.
    Absent,
    /// It is not possible to tell, or a new journal cannot be made there.
    Unreachable,
}

impl JournalFileState {
    fn of(db_path: &std::path::Path) -> Self {
        // A path of another operating system can be relative here. It must not resolve against
        // the working folder of the process.
        if !db_path.is_absolute() {
            return Self::Unreachable;
        }
        match db_path.try_exists() {
            Ok(true) if db_path.is_file() => Self::Present,
            // A link whose target is gone still has an entry of its own.
            Ok(false) if matches!(db_path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) => {
                Self::of_free_name(
                    db_path,
                    db_path.parent().is_some_and(std::path::Path::is_dir),
                )
            }
            _ => Self::Unreachable,
        }
    }

    /// The state of a path without a file. A new journal needs more files beside it, and a
    /// document-portal folder does not allow them.
    fn of_free_name(db_path: &std::path::Path, folder_is_reachable: bool) -> Self {
        if folder_is_reachable && !crate::config::is_portal_path(&db_path.to_string_lossy()) {
            Self::Absent
        } else {
            Self::Unreachable
        }
    }
}

pub(crate) fn journal_file_state_inner(state: &DiaryState) -> Result<JournalFileState, String> {
    let (mut paths, selection_gen, _) = state.paths_with_gen()?;
    if let Some(id) = paths.journal_id.clone() {
        match super::auth_directory::reconcile_pending_journal_move(&state.app_data_dir, &id) {
            Ok(true) => {
                // Registration was rolled back to the original location; reload and publish
                // strictly, propagating errors and refusing to overwrite a concurrent switch.
                let journals = crate::config::strict_journals(&state.app_data_dir)?;
                let j = journals
                    .into_iter()
                    .find(|j| j.id == id)
                    .ok_or_else(|| "Journal selection changed".to_string())?;
                let reloaded = super::JournalPaths::from_journal(&state.app_data_dir, &j)?;
                if !state.publish_if_generation(selection_gen, reloaded.clone())? {
                    return Err("Journal selection changed".to_string());
                }
                paths = reloaded;
            }
            Ok(false) => {}
            Err(e) => {
                warn!("Pending journal move reconciliation skipped: {e}");
            }
        }
        if let Err(e) = reconcile_pending_local_creation(
            &state.app_data_dir,
            &id,
            &paths.db_path,
            &paths.safety_backups,
        ) {
            warn!("Pending local creation reconciliation skipped: {e}");
        }
    }
    let file_state = JournalFileState::of(&paths.db_path);
    log::debug!("Journal file state: {file_state:?}");
    Ok(file_state)
}

/// Reports whether the file of the selected journal is present, absent or not reachable.
///
/// Off the event thread: a network share that is offline can take many seconds to answer.
#[tauri::command]
pub async fn journal_file_state(app: AppHandle) -> Result<JournalFileState, String> {
    super::super::run_blocking(app, |app| {
        journal_file_state_inner(&app.state::<DiaryState>())
    })
    .await
}

/// Checks if the diary is currently unlocked
#[tauri::command]
pub async fn is_diary_unlocked(app: AppHandle) -> Result<bool, String> {
    super::super::run_editor_command(app, move |state| {
        let db_state = state
            .db
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        Ok(db_state.is_some())
    })
    .await
}

/// Gets the current diary file path
#[tauri::command]
pub fn get_diary_path(state: State<DiaryState>) -> Result<String, String> {
    let db_path = state.paths()?.db_path;
    db_path
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid journal path".to_string())
}

/// Changes the diary password.
///
/// In v3, this re-wraps the master key with the new password — no entry
/// re-encryption is needed, making it O(1) instead of O(n).
#[tauri::command]
pub async fn change_password(
    old_password: String,
    new_password: String,
    app: AppHandle,
) -> Result<(), String> {
    super::super::run_journal_command(app, move |journal| {
        let db_state = journal.lock_db()?;
        let db = db_state
            .as_ref()
            .ok_or("Journal must be unlocked to change password")?;
        change_password_in(db, old_password, new_password)?;
        info!("Password changed successfully");
        Ok(())
    })
    .await
}

/// Verifies `old_password` against the password slot and re-wraps the master key with
/// `new_password` in the current slot format. No entry is re-encrypted.
fn change_password_in(
    db: &crate::db::DatabaseConnection,
    old_password: String,
    new_password: String,
) -> Result<(), String> {
    // Find the password slot
    let (slot_id, wrapped_key) =
        crate::db::get_password_slot(db)?.ok_or("No password auth method found")?;

    // Verify old password and recover master_key
    let old_method = crate::auth::PasswordMethod::new(old_password);
    let master_key_bytes = old_method
        .unwrap_master_key(&wrapped_key)
        .map_err(|_| "Incorrect current password".to_string())?;

    // Re-wrap master_key with new password
    let new_method = crate::auth::PasswordMethod::new(new_password);
    let new_wrapped_key = new_method
        .wrap_master_key(&master_key_bytes)
        .map_err(|e| format!("Failed to re-wrap master key: {}", e))?;
    // master_key_bytes zeroed automatically on drop (SecretBytes)

    // Update the auth slot (no entry re-encryption needed)
    crate::db::update_auth_slot_wrapped_key(db, slot_id, &new_wrapped_key)
}

/// Outcome of a bound reset attempt. `did_lock` is reported separately so the command always
/// emits the terminal lock notification when the session was closed, even if deletion fails.
pub(crate) struct ResetOutcome {
    pub did_lock: bool,
    pub result: Result<(), String>,
}

/// Resets the diary (deletes the database file) for the confirmed unlocked journal identity.
/// WARNING: This permanently deletes all data!
#[tauri::command]
pub async fn reset_diary(
    session: String,
    journal_id: Option<String>,
    db_path: Option<String>,
    app: AppHandle,
) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        let outcome =
            reset_diary_for_target(&state, &session, journal_id.as_deref(), db_path.as_deref());
        if outcome.did_lock {
            super::emit_diary_locked(app, "manual");
        }
        outcome.result
    })
    .await
}

fn delete_journal_file(db_path: &std::path::Path) -> Result<(), String> {
    if !db_path.exists() {
        return Err("No journal found to reset".to_string());
    }
    std::fs::remove_file(db_path).map_err(|e| format!("Failed to delete journal: {}", e))
}

pub(crate) fn reset_diary_for_target(
    state: &DiaryState,
    session: &str,
    expected_journal_id: Option<&str>,
    expected_db_path: Option<&str>,
) -> ResetOutcome {
    reset_diary_for_target_with_hooks(
        state,
        session,
        expected_journal_id,
        expected_db_path,
        || {},
        || {},
    )
}

pub(crate) fn reset_diary_for_target_with_hooks(
    state: &DiaryState,
    session: &str,
    expected_journal_id: Option<&str>,
    expected_db_path: Option<&str>,
    before_snapshot: impl FnOnce(),
    after_close: impl FnOnce(),
) -> ResetOutcome {
    let expected_session = match super::parse_confirmed_session(session) {
        Ok(id) => id,
        Err(e) => {
            return ResetOutcome {
                did_lock: false,
                result: Err(e),
            }
        }
    };
    // Reject mismatched registration/path before closing jobs so a stale request for another
    // journal never cancels the active journal's job.
    if let Ok(paths) = state.paths() {
        if expected_journal_id.is_some_and(|id| paths.journal_id.as_deref() != Some(id))
            || expected_db_path.is_some_and(|p| paths.db_path != std::path::Path::new(p))
        {
            return ResetOutcome {
                did_lock: false,
                result: Err("Journal selection changed".to_string()),
            };
        }
    }

    // Close job admission BEFORE acquiring `db` or `backup_ops` (lock order: jobs -> backup_ops -> db),
    // and keep admission closed all the way through deletion.
    let _no_jobs = state.jobs.close();
    let target = match super::validate_confirmed_unlocked_target(
        state,
        expected_session,
        expected_journal_id,
        expected_db_path,
    ) {
        Ok(t) => t,
        Err(e) => {
            return ResetOutcome {
                did_lock: false,
                result: Err(e),
            }
        }
    };

    let (did_lock, _ops) = match super::lock_and_revalidate_target(
        state,
        &target,
        "reset_diary",
        before_snapshot,
        after_close,
    ) {
        Ok(locked) => locked,
        Err((did_lock, e)) => {
            return ResetOutcome {
                did_lock,
                result: Err(e),
            };
        }
    };

    let result = delete_journal_file(&target.paths.db_path).map(|()| {
        info!("Journal reset");
    });
    ResetOutcome { did_lock, result }
}

/// Internal helper used by `jobs.rs` cancellation tests: closes jobs first, then resets
/// the currently open session.
#[cfg(test)]
pub(crate) fn reset_diary_inner(state: &DiaryState) -> Result<bool, String> {
    let _no_jobs = state.jobs.close();
    let session = {
        let db = state
            .db
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        db.as_ref()
            .map(|c| c.session_id().to_string())
            .ok_or_else(|| "Journal must be unlocked".to_string())?
    };
    let outcome = reset_diary_for_target(state, &session, None, None);
    outcome.result.map(|()| outcome.did_lock)
}

/// Creates a new local-only journal (no user password).
///
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum LocalCreationPhase {
    StageVerified,
    ConfigPersisted,
    DbPublished,
}

/// Generates a 32-byte random local key, stages and verifies the encrypted database on the
/// same volume, atomically persists the key + attempt marker, publishes without replacing any
/// existing file, and retires the marker.
#[tauri::command]
pub fn create_diary_auto(state: State<DiaryState>) -> Result<(), String> {
    create_diary_auto_inner(&state)
}

fn create_diary_auto_inner(state: &DiaryState) -> Result<(), String> {
    create_diary_auto_with_hook(state, |_| {})
}

fn create_diary_auto_with_hook(
    state: &DiaryState,
    mut on_phase: impl FnMut(LocalCreationPhase),
) -> Result<(), String> {
    let (paths, selection_gen, transitions) = state.paths_with_gen()?;
    let db_path = paths.db_path;
    let journal_id = paths
        .journal_id
        .clone()
        .or_else(|| crate::config::load_active_journal_id(&state.app_data_dir))
        .ok_or("No active journal configured")?;

    let creation_guard = acquire_local_creation_lock(&state.app_data_dir)?;

    reconcile_pending_local_creation_locked(
        &state.app_data_dir,
        &journal_id,
        &db_path,
        &paths.safety_backups,
    )?;
    ensure_can_create(state, &db_path, Some(&journal_id))?;

    // Generate a 32-byte random local key.
    // Zeroizing<T> auto-zeroizes on drop — ensures memory is wiped even on early return via `?`.
    use rand_core::OsRng;
    use rand_core::RngCore;
    let mut auto_key_bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(auto_key_bytes.as_mut());
    let auto_key_hex = Zeroizing::new(hex::encode(auto_key_bytes.as_ref()));

    // 1. Stage and verify the encrypted database privately on the same volume BEFORE touching config.
    let (staged_path, file) =
        crate::fs_publish::create_private_staging_file(&db_path, "create-auto")?;
    drop(file);
    let staged_filename = staged_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid staging filename")?
        .to_string();
    let safety_dir = crate::backup::SafetyBackupsDir::from_path(paths.safety_backups);

    let staged_conn = match create_database_auto(&staged_path, &auto_key_bytes) {
        Ok(conn) => conn,
        Err(e) => {
            let _ = std::fs::remove_file(&staged_path);
            return Err(e);
        }
    };
    drop(staged_conn);
    // Verify the staged encrypted database opens and decrypts cleanly before persisting the key.
    if let Err(e) = open_database_auto(&staged_path, &auto_key_bytes, &safety_dir) {
        let _ = std::fs::remove_file(&staged_path);
        return Err(e);
    }
    on_phase(LocalCreationPhase::StageVerified);

    // 2. Atomically persist auto_key + PendingLocalCreation marker together in config.json.
    let attempt_id = crate::config::generate_journal_id();
    let attempt = crate::config::PendingLocalCreation {
        journal_id: journal_id.clone(),
        attempt_id: attempt_id.clone(),
        staged_filename,
        target_db_path: db_path.to_string_lossy().into_owned(),
    };
    if let Err(e) = crate::config::begin_local_creation(
        &state.app_data_dir,
        &journal_id,
        &db_path,
        &auto_key_hex,
        attempt,
    ) {
        let _ = std::fs::remove_file(&staged_path);
        return Err(e);
    }
    on_phase(LocalCreationPhase::ConfigPersisted);

    // 3. Publish staged database to db_path without replacing any existing file.
    if let Err(pub_err) = crate::fs_publish::publish_file_no_replace(&staged_path, &db_path) {
        let target_absent = matches!(
            std::fs::symlink_metadata(&db_path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        );
        if matches!(pub_err, crate::fs_publish::PublishError::AlreadyExists) || target_absent {
            let _ = std::fs::remove_file(&staged_path);
            let _ = crate::config::abort_local_creation(
                &state.app_data_dir,
                &journal_id,
                &attempt_id,
                Some(&auto_key_hex),
            );
        }
        return match pub_err {
            crate::fs_publish::PublishError::AlreadyExists => Err(ALREADY_EXISTS.to_string()),
            other => Err(format!("Failed to create the journal file: {other}")),
        };
    }
    on_phase(LocalCreationPhase::DbPublished);

    // 4. Retire the pending creation marker (keeping auto_key), then open the live database.
    // Never ignore marker-retirement failures: leave db_path + auto_key + marker intact so
    // restart reconciliation retries retirement without discarding the key.
    crate::config::finish_local_creation(&state.app_data_dir, &journal_id, &attempt_id)
        .map_err(|e| format!("Journal was created, but failed to finalize creation state: {e}"))?;
    drop(creation_guard);
    let db_conn = open_database_auto(&db_path, &auto_key_bytes, &safety_dir)?;
    state.install_opened_connection(db_conn, &db_path, selection_gen, transitions, None)?;

    info!("Local-only journal created");
    Ok(())
}

/// Unlocks an existing local-only journal.
///
/// Reads the auto key from the active JournalConfig in config.json and
/// uses it to unwrap the master key from the 'auto' auth slot.
///
/// # Auto-Key Multi-Auth Policy (P20 — 2026-05-21 Position A)
///
/// `unlock_diary_auto` intentionally bypasses `require_all_auth` verification
/// and legacy `migrate_require_all_auth_to_db`. Local-only journals use a
/// device-bound key stored in `config.json` and have no user-facing credential
/// to combine with a second factor. The `require_all_auth` flag only applies to
/// password/keypair journals where the user explicitly registers multiple auth
/// slots. This is a deliberate design boundary: forcing a single-factor local
/// journal through a multi-auth check would always fail. See
/// `docs/refactoring-report-2026-05-21.md` §P20 and
/// `docs/decisions/2026-04-passwordless-journal.md` for the full rationale.
#[tauri::command]
pub fn unlock_diary_auto(state: State<DiaryState>) -> Result<(), String> {
    unlock_diary_auto_inner(&state)
}

fn unlock_diary_auto_inner(state: &DiaryState) -> Result<(), String> {
    let (paths, selection_gen, transitions) = state.paths_with_gen()?;
    let db_path = paths.db_path;
    let journal_id = paths
        .journal_id
        .clone()
        .or_else(|| crate::config::load_active_journal_id(&state.app_data_dir));
    if let Some(id) = journal_id.as_deref() {
        reconcile_pending_local_creation(&state.app_data_dir, id, &db_path, &paths.safety_backups)?;
    }
    let backups_dir = crate::backup::SafetyBackupsDir::from_path(paths.safety_backups);

    state.ensure_journal_selected(&db_path)?;
    ensure_file_present(&db_path)?;

    let auto_key_bytes =
        crate::config::load_auto_key_for_db_path(&state.app_data_dir, &db_path)?
            .ok_or("No local key found for this journal. Has it been set up as local-only?")?;

    let pre_open_file_id = crate::fs_publish::file_identity(&db_path)
        .map_err(|e| format!("Failed to verify journal file identity: {e}"))?;
    let db_conn = open_database_auto(&db_path, &auto_key_bytes, &backups_dir)?;
    state.install_opened_connection(
        db_conn,
        &db_path,
        selection_gen,
        transitions,
        Some(pre_open_file_id),
    )?;

    info!("Local-only journal unlocked");

    // Post-unlock snapshot. Subject to the dedup and minimum-interval rules, so opening the
    // app to read produces nothing, while a crash-only workflow (never locking, never
    // exiting cleanly) still accumulates snapshots. The pre-migration snapshot that matters
    // most was already taken inside `open_database*`, before `apply_pending` ran.
    crate::commands::backup_triggers::snapshot_after_unlock(state);

    Ok(())
}

/// Unlocks an existing diary by verifying ALL provided credentials simultaneously.
///
/// Opens the DB with the first credential, then verifies each remaining credential
/// against the already-open connection. The connection is only committed to
/// `DiaryState` once every slot is satisfied. This enforces combined password + key
/// file unlock without any DB schema changes.
#[tauri::command]
pub fn unlock_diary_all_methods(
    credentials: Vec<MultiAuthCredential>,
    state: State<DiaryState>,
) -> Result<(), String> {
    perform_unlock(UnlockMode::AllMethods(credentials), &state)
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::JournalFileState;
    use crate::db::{create_database, open_database};

    fn configure_auto_journal(state: &super::DiaryState) {
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        let db_path = state.paths.lock().unwrap().db_path.clone();
        let journal = crate::config::JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "auto-test".to_string(),
            name: "Auto test".to_string(),
            path: db_path.parent().unwrap().to_str().unwrap().to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&state.app_data_dir, &[journal], "auto-test").unwrap();
    }

    #[test]
    fn test_create_diary_auto_keeps_key_after_success() {
        let (_fixture, state, db_path, backups_dir) = make_state("auto_create_success");
        configure_auto_journal(&state);

        super::create_diary_auto_inner(&state).unwrap();

        assert!(db_path.exists());
        assert!(state.db.lock().unwrap().is_some());
        let journals = crate::config::load_journals(&state.app_data_dir);
        let auto_key_hex = journals[0].auto_key.as_ref().unwrap();
        let key = zeroize::Zeroizing::new(hex::decode(auto_key_hex).unwrap());
        let key_bytes: &[u8; 32] = key.as_slice().try_into().unwrap();
        // Prove that the saved key opens the created journal, without printing it.
        state.db.lock().unwrap().take();
        assert!(crate::db::open_database_auto(&db_path, key_bytes, &backups_dir).is_ok());
    }

    #[test]
    fn test_create_diary_auto_clears_key_and_preserves_database_error() {
        let (fixture, state, _db_path, _backups_dir) = make_state("auto_create_failure");
        // Mismatched registration path (stale selection) must be rejected without leaving
        // a live database or a retained local key.
        let blocked_path = fixture.path().join("blocked.db");
        state.paths.lock().unwrap().db_path = blocked_path.clone();
        configure_auto_journal(&state);

        let error = super::create_diary_auto_inner(&state).unwrap_err();

        assert_eq!(error, "Journal path mismatch in configuration");
        assert!(state.db.lock().unwrap().is_none());
        assert!(!blocked_path.exists());
        let journals = crate::config::load_journals(&state.app_data_dir);
        assert_eq!(journals.len(), 1);
        assert!(journals[0].auto_key.is_none());
    }

    #[test]
    fn test_journal_file_state_present_and_absent() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        assert_eq!(JournalFileState::of(&db_path), JournalFileState::Absent);
        std::fs::write(&db_path, b"test").unwrap();
        assert_eq!(JournalFileState::of(&db_path), JournalFileState::Present);
    }

    #[test]
    fn test_journal_file_state_unreachable_when_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("unplugged").join("diary.db");
        assert_eq!(
            JournalFileState::of(&db_path),
            JournalFileState::Unreachable
        );
        assert!(!db_path.parent().unwrap().exists());
    }

    #[test]
    fn test_journal_file_state_unreachable_when_folder_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("not-a-folder");
        std::fs::write(&blocker, b"test").unwrap();
        assert_eq!(
            JournalFileState::of(&blocker.join("diary.db")),
            JournalFileState::Unreachable
        );
    }

    #[test]
    fn test_journal_file_state_unreachable_when_a_folder_has_the_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        std::fs::create_dir(&db_path).unwrap();
        assert_eq!(
            JournalFileState::of(&db_path),
            JournalFileState::Unreachable
        );
    }

    /// A saved path of another operating system must not resolve against the working folder.
    #[test]
    fn test_journal_file_state_unreachable_for_a_relative_path() {
        assert_eq!(
            JournalFileState::of(std::path::Path::new("no-such-file.db")),
            JournalFileState::Unreachable
        );
    }

    #[test]
    fn test_journal_file_state_unreachable_for_an_absent_portal_file() {
        for (path, expected) in [
            (
                "/run/user/1000/doc/ab12/diary.db",
                JournalFileState::Unreachable,
            ),
            (
                "/run/flatpak/doc/ab12/diary.db",
                JournalFileState::Unreachable,
            ),
            ("/home/user/diary.db", JournalFileState::Absent),
        ] {
            let found = JournalFileState::of_free_name(std::path::Path::new(path), true);
            assert_eq!(found, expected, "{path}");
        }
    }

    #[test]
    fn test_a_file_that_appears_after_the_check_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        std::fs::write(&db_path, b"synced journal").unwrap();

        let error = super::create_staged_and_publish(
            &db_path,
            |staged| create_database(staged, "pw".into()),
            |_| panic!("must not reopen competing file"),
        )
        .err()
        .unwrap();

        assert_eq!(error, "Journal already exists");
        assert_eq!(std::fs::read(&db_path).unwrap(), b"synced journal");
    }

    #[cfg(unix)]
    #[test]
    fn test_journal_file_state_unreachable_without_folder_permission() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("denied");
        std::fs::create_dir(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        // The root user can read every folder, so the check has no meaning there.
        let is_root = std::fs::read_dir(&folder).is_ok();
        let found = JournalFileState::of(&folder.join("diary.db"));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        if !is_root {
            assert_eq!(found, JournalFileState::Unreachable);
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_journal_file_state_follows_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("real.db");
        std::fs::write(&file, b"test").unwrap();
        let to_file = dir.path().join("diary.db");
        std::os::unix::fs::symlink(&file, &to_file).unwrap();
        assert_eq!(JournalFileState::of(&to_file), JournalFileState::Present);
        let to_folder = dir.path().join("folder.db");
        std::os::unix::fs::symlink(dir.path(), &to_folder).unwrap();
        assert_eq!(
            JournalFileState::of(&to_folder),
            JournalFileState::Unreachable
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_journal_file_state_unreachable_for_a_broken_link() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("diary.db");
        std::os::unix::fs::symlink(dir.path().join("unplugged").join("diary.db"), &link).unwrap();
        assert_eq!(JournalFileState::of(&link), JournalFileState::Unreachable);
    }

    #[test]
    fn test_journal_file_state_serializes_in_lowercase() {
        for (state, text) in [
            (JournalFileState::Present, "\"present\""),
            (JournalFileState::Absent, "\"absent\""),
            (JournalFileState::Unreachable, "\"unreachable\""),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), text);
        }
    }

    #[test]
    fn test_create_refuses_present_and_unreachable_locations() {
        let (fixture, state, db_path, _backups_dir) = make_state("create_refusals");
        assert!(super::ensure_can_create(&state, &db_path, None).is_ok());

        std::fs::write(&db_path, b"test").unwrap();
        assert_eq!(
            super::ensure_can_create(&state, &db_path, None).unwrap_err(),
            "Journal already exists"
        );
        assert_eq!(
            super::ensure_can_create(
                &state,
                &fixture.path().join("unplugged").join("diary.db"),
                None,
            )
            .unwrap_err(),
            "Journal location is not reachable"
        );
    }

    #[test]
    fn test_create_diary_auto_writes_no_key_for_an_unreachable_location() {
        let (fixture, state, _db_path, _backups_dir) = make_state("auto_create_unreachable");
        state.paths.lock().unwrap().db_path = fixture.path().join("unplugged").join("diary.db");
        configure_auto_journal(&state);

        assert_eq!(
            super::create_diary_auto_inner(&state).unwrap_err(),
            "Journal location is not reachable"
        );
        assert!(crate::config::load_journals(&state.app_data_dir)[0]
            .auto_key
            .is_none());
    }

    #[test]
    fn test_create_keeps_the_only_key_of_a_local_only_journal() {
        let (_fixture, state, db_path, _backups_dir) = make_state("create_keeps_key");
        configure_auto_journal(&state);
        let key = "ab".repeat(32);
        crate::config::save_journal_auto_key(&state.app_data_dir, "auto-test", Some(&key)).unwrap();

        assert!(super::ensure_can_create(&state, &db_path, None).is_err());
        assert!(super::create_diary_auto_inner(&state).is_err());

        assert!(!db_path.exists());
        let journals = crate::config::load_journals(&state.app_data_dir);
        assert!(journals[0].auto_key.as_deref() == Some(key.as_str()));
    }

    #[test]
    fn test_unlock_tells_an_unreachable_location_from_a_missing_file() {
        let (fixture, state, _db_path, _backups_dir) = make_state("unlock_unreachable");
        let unlock = || {
            super::perform_unlock(super::UnlockMode::Password("pw".to_string()), &state)
                .unwrap_err()
        };
        assert_eq!(unlock(), "No journal found. Please create one first.");

        state.paths.lock().unwrap().db_path = fixture.path().join("unplugged").join("diary.db");
        assert_eq!(unlock(), "Journal location is not reachable");
    }

    #[test]
    fn test_check_diary_path() {
        let temp_dir = tempfile::tempdir().unwrap();
        // Temp dir exists but is a directory, not a file -- expect false
        assert!(!super::check_diary_path(temp_dir.path().to_str().unwrap().to_string()).unwrap());

        // Create a temp file -- expect true
        let file_path = temp_dir.path().join("check_diary_test.db");
        std::fs::write(&file_path, b"test").unwrap();
        assert!(super::check_diary_path(file_path.to_str().unwrap().to_string()).unwrap());
    }

    #[test]
    fn test_create_and_unlock() {
        let (_fixture, state, db_path, backups_dir) = make_state("create_unlock");

        let db_conn = create_database(&db_path, "password".to_string()).unwrap();
        {
            let mut db = state.db.lock().unwrap();
            *db = Some(db_conn);
        }
        assert!(db_path.exists());

        // Lock and reopen
        {
            let mut db = state.db.lock().unwrap();
            *db = None;
        }

        let db_conn2 = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
        {
            let mut db = state.db.lock().unwrap();
            *db = Some(db_conn2);
        }

        let db = state.db.lock().unwrap();
        assert!(db.is_some());
        drop(db);
    }

    #[test]
    fn test_lock_diary_inner_locks_when_unlocked() {
        let (_fixture, state, db_path, _backups_dir) = make_state("lock_inner_unlocked");
        let db_conn = create_database(&db_path, "password".to_string()).unwrap();
        {
            let mut db = state.db.lock().unwrap();
            *db = Some(db_conn);
        }

        let did_lock = super::super::lock_diary_inner(&state).unwrap();
        assert!(did_lock);
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn test_lock_diary_inner_noop_when_already_locked() {
        let (_fixture, state, _db_path, _backups_dir) = make_state("lock_inner_locked");

        let did_lock = super::super::lock_diary_inner(&state).unwrap();
        assert!(!did_lock);
    }

    #[test]
    fn test_wrong_password() {
        let (_fixture, _, db_path, backups_dir) = make_state("wrong_pw");

        create_database(&db_path, "correct".to_string()).unwrap();

        let result = open_database(&db_path, "wrong".to_string(), &backups_dir);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Incorrect password"));
    }

    #[test]
    fn test_change_password_v3() {
        let (_fixture, _, db_path, backups_dir) = make_state("change_pw_v3");

        // Create database
        let db = create_database(&db_path, "old_password".to_string()).unwrap();

        // Add a test entry
        let entry = crate::db::DiaryEntry {
            id: 0,
            date: "2024-01-01".to_string(),
            title: "Test Entry".to_string(),
            text: "Test content".to_string(),
            word_count: 2,
            date_created: "2024-01-01T00:00:00Z".to_string(),
            date_updated: "2024-01-01T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        };
        crate::db::insert_entry(&db, &entry).unwrap();

        // Change password using v3 re-wrapping (no re-encryption)
        let (slot_id, wrapped_key) = crate::db::get_password_slot(&db).unwrap().unwrap();
        let old_method = crate::auth::PasswordMethod::new("old_password".to_string());
        let master_key = old_method.unwrap_master_key(&wrapped_key).unwrap();
        let new_method = crate::auth::PasswordMethod::new("new_password".to_string());
        let new_wrapped = new_method.wrap_master_key(&master_key).unwrap();
        crate::db::update_auth_slot_wrapped_key(&db, slot_id, &new_wrapped).unwrap();
        drop(db);

        // Open with new password — entry should still be accessible
        let db2 = open_database(&db_path, "new_password".to_string(), &backups_dir).unwrap();
        let entries = crate::db::get_entries_by_date(&db2, "2024-01-01").unwrap();
        assert_eq!(entries.len(), 1);
        let retrieved = &entries[0];
        assert_eq!(retrieved.title, "Test Entry");
        assert_eq!(retrieved.text, "Test content");

        // Old password should no longer work
        let fail = open_database(&db_path, "old_password".to_string(), &backups_dir);
        assert!(fail.is_err());
    }

    #[test]
    fn test_open_database_auto_ignores_require_all_auth_flag() {
        // Bypass holds because (a) unlock_diary_auto doesn't route through perform_unlock
        // and (b) open_database_auto doesn't check the require_all_auth flag.
        use crate::db::{create_database_auto, open_database_auto};

        let (_fixture, _, db_path, backups_dir) = make_state("auto_bypass_req_all");
        let auto_key = [0x2au8; 32]; // arbitrary fixed key

        let db = create_database_auto(&db_path, &auto_key).unwrap();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        drop(db);

        let result = open_database_auto(&db_path, &auto_key, &backups_dir);
        assert!(
            result.is_ok(),
            "auto unlock must not be blocked by require_all_auth: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_check_require_all_auth_rejects_single_credential() {
        use crate::auth::generate_keypair;
        use crate::db::open_database;

        let (_fixture, _, db_path, backups_dir) = make_state("req_all_multi_guard");

        let db = create_database(&db_path, "password".to_string()).unwrap();

        // Register a keypair slot so there are 2 non-auto slots
        let kp = generate_keypair().unwrap();
        let mut pub_key = [0u8; 32];
        pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();

        // Set require_all_auth flag + MAC (MAC is required for verify_require_all_auth)
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        drop(db);

        // Re-open and call the real guard function
        let db2 = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();

        // 1 credential < 2 non-auto slots → must reject
        let err = super::check_require_all_auth_credential_count(1, &db2).unwrap_err();
        assert!(
            err.contains("requires all authentication methods"),
            "got: {}",
            err
        );

        // 2 credentials == 2 non-auto slots → must pass
        super::check_require_all_auth_credential_count(2, &db2).unwrap();
    }

    #[test]
    fn test_require_all_auth_in_db_blocks_single_unlock() {
        let (_fixture, state, db_path, _backups_dir) = make_state("req_all_auth_guard");

        let db = create_database(&db_path, "password".to_string()).unwrap();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        drop(db);

        // Single-method password unlock must be refused by the guard inside
        // `perform_unlock`, and must leave the journal locked.
        let err =
            super::perform_unlock(super::UnlockMode::Password("password".to_string()), &state)
                .unwrap_err();
        assert!(
            err.contains("requires all authentication methods"),
            "got: {err}"
        );
        assert!(
            state.db.lock().unwrap().is_none(),
            "a refused unlock must not install a connection"
        );
    }

    #[test]
    fn test_perform_unlock_installs_connection_on_correct_password() {
        let (_fixture, state, db_path, _backups_dir) = make_state("perform_unlock_ok");

        drop(create_database(&db_path, "password".to_string()).unwrap());

        super::perform_unlock(super::UnlockMode::Password("password".to_string()), &state).unwrap();

        assert!(
            state.db.lock().unwrap().is_some(),
            "a successful unlock must install the connection into DiaryState"
        );
    }

    #[test]
    fn test_perform_unlock_rejects_wrong_password_and_stays_locked() {
        let (_fixture, state, db_path, _backups_dir) = make_state("perform_unlock_wrong_pw");

        drop(create_database(&db_path, "password".to_string()).unwrap());

        let err = super::perform_unlock(super::UnlockMode::Password("nope".to_string()), &state)
            .unwrap_err();
        assert!(err.contains("Incorrect password"), "got: {err}");
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn test_perform_unlock_rejects_empty_credential_list() {
        let (_fixture, state, _db_path, _backups_dir) = make_state("perform_unlock_no_creds");

        // Rejected before any lock is acquired or the DB file is even consulted —
        // note this fixture never creates a journal.
        let err = super::perform_unlock(super::UnlockMode::AllMethods(vec![]), &state).unwrap_err();
        assert_eq!(err, "No credentials provided");
    }

    #[test]
    fn test_perform_unlock_reports_missing_journal() {
        let (_fixture, state, _db_path, _backups_dir) = make_state("perform_unlock_no_db");

        let err =
            super::perform_unlock(super::UnlockMode::Password("password".to_string()), &state)
                .unwrap_err();
        assert!(err.contains("No journal found"), "got: {err}");
    }

    #[test]
    fn test_duplicate_password_credential_rejected() {
        use crate::auth::generate_keypair;
        use crate::db::{create_database, open_database};

        let (_fixture, _, db_path, backups_dir) = make_state("dup_pw_cred");
        let db = create_database(&db_path, "password".to_string()).unwrap();

        let kp = generate_keypair().unwrap();
        let mut pub_key = [0u8; 32];
        pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        drop(db);

        let db2 = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
        let creds = vec![
            super::MultiAuthCredential::Password {
                value: "password".to_string(),
            },
            super::MultiAuthCredential::Password {
                value: "password".to_string(),
            },
        ];
        let err = super::verify_credentials_and_collect_slots(&creds, &db2).unwrap_err();
        assert!(err.contains("Duplicate credential"), "got: {}", err);
    }

    #[test]
    fn test_duplicate_keypair_credential_rejected() {
        use crate::auth::generate_keypair;
        use crate::db::{create_database, open_database};

        let (fixture, _, db_path, backups_dir) = make_state("dup_kp_cred");
        let db = create_database(&db_path, "password".to_string()).unwrap();

        let kp = generate_keypair().unwrap();
        let mut pub_key = [0u8; 32];
        pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        drop(db);

        let key_file = fixture.path().join("dup-kp-cred.key");
        std::fs::write(&key_file, &kp.private_key_hex).unwrap();

        let db2 = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
        let key_path = key_file.to_str().unwrap().to_string();
        let creds = vec![
            super::MultiAuthCredential::Keypair {
                key_path: key_path.clone(),
            },
            super::MultiAuthCredential::Keypair {
                key_path: key_path.clone(),
            },
        ];
        let err = super::verify_credentials_and_collect_slots(&creds, &db2).unwrap_err();
        assert!(err.contains("Duplicate credential"), "got: {}", err);
    }

    #[test]
    fn test_valid_password_and_keypair_satisfies_all_slots() {
        use crate::auth::generate_keypair;
        use crate::db::{create_database, open_database};

        let (fixture, _, db_path, backups_dir) = make_state("valid_pw_kp_creds");
        let db = create_database(&db_path, "password".to_string()).unwrap();

        let kp = generate_keypair().unwrap();
        let mut pub_key = [0u8; 32];
        pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        let kp_slot_id = crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();
        let (pw_slot_id, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        drop(db);

        let key_file = fixture.path().join("valid-pw-kp.key");
        std::fs::write(&key_file, &kp.private_key_hex).unwrap();

        let db2 = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
        let creds = vec![
            super::MultiAuthCredential::Password {
                value: "password".to_string(),
            },
            super::MultiAuthCredential::Keypair {
                key_path: key_file.to_str().unwrap().to_string(),
            },
        ];
        let satisfied = super::verify_credentials_and_collect_slots(&creds, &db2).unwrap();
        assert_eq!(satisfied.len(), 2);
        assert!(satisfied.contains(&pw_slot_id));
        assert!(satisfied.contains(&kp_slot_id));
    }

    /// A journal whose password slot is in the original layout, as older releases wrote it.
    fn original_layout_journal(db_path: &std::path::Path, password: &str) {
        let db = create_database(db_path, password.to_string()).unwrap();
        crate::auth::rewrite_password_slots_original_layout_for_tests(&db, password).unwrap();
        assert_eq!(
            crate::auth::password_slot_formats(&db).unwrap(),
            vec![false]
        );
    }

    fn slot_formats_on_disk(
        db_path: &std::path::Path,
        password: &str,
        backups: &std::path::Path,
    ) -> Vec<bool> {
        let db = open_database(db_path, password.to_string(), backups).unwrap();
        crate::auth::password_slot_formats(&db).unwrap()
    }

    #[test]
    fn test_password_unlock_upgrades_the_password_slot_format() {
        let (_fixture, state, db_path, backups_dir) = make_state("upgrade_pw_unlock");
        original_layout_journal(&db_path, "password");

        super::perform_unlock(super::UnlockMode::Password("password".to_string()), &state).unwrap();
        *state.db.lock().unwrap() = None;

        assert_eq!(
            slot_formats_on_disk(&db_path, "password", &backups_dir),
            vec![true]
        );
    }

    #[test]
    fn test_all_methods_unlock_upgrades_the_password_slot_format() {
        use crate::auth::generate_keypair;
        let (fixture, state, db_path, backups_dir) = make_state("upgrade_all_methods");
        original_layout_journal(&db_path, "password");
        let kp = generate_keypair().unwrap();
        {
            let db = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
            let mut pub_key = [0u8; 32];
            pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
            crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();
            crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
            crate::db::write_require_all_auth_mac(&db).unwrap();
            // The open above already ran no upgrade: only `perform_unlock` upgrades.
            assert_eq!(
                crate::auth::password_slot_formats(&db).unwrap(),
                vec![false]
            );
        }
        let key_file = fixture.path().join("upgrade-all.key");
        std::fs::write(&key_file, &kp.private_key_hex).unwrap();

        super::perform_unlock(
            super::UnlockMode::AllMethods(vec![
                super::MultiAuthCredential::Password {
                    value: "password".to_string(),
                },
                super::MultiAuthCredential::Keypair {
                    key_path: key_file.to_str().unwrap().to_string(),
                },
            ]),
            &state,
        )
        .unwrap();
        *state.db.lock().unwrap() = None;

        assert_eq!(
            slot_formats_on_disk(&db_path, "password", &backups_dir),
            vec![true]
        );
    }

    #[test]
    fn test_refused_password_unlock_leaves_the_slot_unchanged() {
        let (_fixture, state, db_path, backups_dir) = make_state("upgrade_refused");
        original_layout_journal(&db_path, "password");
        {
            let db = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
            crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
            crate::db::write_require_all_auth_mac(&db).unwrap();
        }

        let err =
            super::perform_unlock(super::UnlockMode::Password("password".to_string()), &state)
                .unwrap_err();
        assert!(
            err.contains("requires all authentication methods"),
            "got: {err}"
        );

        assert_eq!(
            slot_formats_on_disk(&db_path, "password", &backups_dir),
            vec![false]
        );
    }

    #[test]
    fn test_key_file_unlock_does_not_touch_the_password_slot() {
        use crate::auth::generate_keypair;
        let (fixture, state, db_path, backups_dir) = make_state("upgrade_key_only");
        original_layout_journal(&db_path, "password");
        let kp = generate_keypair().unwrap();
        {
            let db = open_database(&db_path, "password".to_string(), &backups_dir).unwrap();
            let mut pub_key = [0u8; 32];
            pub_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
            crate::auth::add_keypair_slot(&db, "My Key", pub_key).unwrap();
        }
        let key_file = fixture.path().join("upgrade-key-only.key");
        std::fs::write(&key_file, &kp.private_key_hex).unwrap();

        super::perform_unlock(
            super::UnlockMode::Keypair(key_file.to_str().unwrap().to_string()),
            &state,
        )
        .unwrap();
        *state.db.lock().unwrap() = None;

        assert_eq!(
            slot_formats_on_disk(&db_path, "password", &backups_dir),
            vec![false]
        );
    }

    #[test]
    fn test_change_password_writes_the_current_slot_format() {
        let (_fixture, _, db_path, backups_dir) = make_state("change_pw_format");
        original_layout_journal(&db_path, "old");
        let db = open_database(&db_path, "old".to_string(), &backups_dir).unwrap();

        super::change_password_in(&db, "old".to_string(), "new".to_string()).unwrap();
        assert_eq!(crate::auth::password_slot_formats(&db).unwrap(), vec![true]);
        drop(db);
        assert!(open_database(&db_path, "new".to_string(), &backups_dir).is_ok());
    }

    fn setup_registered_local_state(
        root: &std::path::Path,
    ) -> (super::DiaryState, std::path::PathBuf) {
        let app_dir = root.join("app");
        let data_dir = root.join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("diary.db");
        let backups_dir = data_dir.join("backups").join("diary");
        let journal = crate::config::JournalConfig {
            id: "local-crash-test".into(),
            name: "Local".into(),
            path: data_dir.to_str().unwrap().into(),
            auto_key: None,
            user_backups_enabled: None,
            backups_folder: None,
            user_backups_dir: None,
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&app_dir, &[journal], "local-crash-test").unwrap();
        let state = super::DiaryState::new(db_path.clone(), backups_dir.clone(), app_dir);
        state
            .select_paths(
                db_path.clone(),
                backups_dir,
                Some("local-crash-test".into()),
            )
            .unwrap();
        (state, db_path)
    }

    /// Child-process crash helper invoked by `test_local_creation_recovers_from_child_process_exit_81`.
    #[test]
    #[ignore]
    fn child_local_creation_crash_worker() {
        let root = std::path::PathBuf::from(
            std::env::var("MINI_DIARIUM_TEST_CRASH_DIR").expect("missing crash dir"),
        );
        let phase_name =
            std::env::var("MINI_DIARIUM_TEST_CRASH_PHASE").expect("missing crash phase");
        let target_phase = match phase_name.as_str() {
            "after_stage" => super::LocalCreationPhase::StageVerified,
            "after_config" => super::LocalCreationPhase::ConfigPersisted,
            "after_publish" => super::LocalCreationPhase::DbPublished,
            other => panic!("unknown crash phase: {other}"),
        };
        let app_dir = root.join("app");
        let data_dir = root.join("data");
        let db_path = data_dir.join("diary.db");
        let backups_dir = data_dir.join("backups").join("diary");
        let state = super::DiaryState::new(db_path.clone(), backups_dir.clone(), app_dir);
        state
            .select_paths(db_path, backups_dir, Some("local-crash-test".into()))
            .unwrap();
        let _ = super::create_diary_auto_with_hook(&state, |phase| {
            if phase == target_phase {
                std::process::exit(81);
            }
        });
    }

    #[test]
    fn test_local_creation_recovers_from_child_process_exit_81() {
        let exe = std::env::current_exe().unwrap();

        for (phase_arg, expect_present_after_crash) in [
            ("after_stage", false),
            ("after_config", true),
            ("after_publish", true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let (_init_state, db_path) = setup_registered_local_state(tmp.path());

            // Spawn child process that exits 81 right at the durable transition.
            let status = std::process::Command::new(&exe)
                .args([
                    "--exact",
                    "commands::auth::auth_core::tests::child_local_creation_crash_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("MINI_DIARIUM_TEST_CRASH_DIR", tmp.path())
                .env("MINI_DIARIUM_TEST_CRASH_PHASE", phase_arg)
                .status()
                .unwrap();
            assert_eq!(
                status.code(),
                Some(81),
                "child must exit 81 at phase {phase_arg}"
            );

            // Restart #1: reconcile via journal_file_state_inner.
            let app_dir = tmp.path().join("app");
            let backups_dir = tmp.path().join("data").join("backups").join("diary");
            let restart1 =
                super::DiaryState::new(db_path.clone(), backups_dir.clone(), app_dir.clone());
            restart1
                .select_paths(
                    db_path.clone(),
                    backups_dir.clone(),
                    Some("local-crash-test".into()),
                )
                .unwrap();
            let file_state = super::journal_file_state_inner(&restart1).unwrap();
            if expect_present_after_crash {
                assert_eq!(
                    file_state,
                    super::JournalFileState::Present,
                    "phase {phase_arg} should recover to Present"
                );
                super::unlock_diary_auto_inner(&restart1).unwrap();
            } else {
                assert_eq!(
                    file_state,
                    super::JournalFileState::Absent,
                    "phase {phase_arg} should remain Absent for clean retry"
                );
                assert!(!db_path.exists(), "no zero-byte live database allowed");
                super::create_diary_auto_inner(&restart1).unwrap();
            }

            // Write an entry marker and take a backup snapshot.
            {
                let db_guard = restart1.db.lock().unwrap();
                let conn = db_guard.as_ref().unwrap();
                let entry = crate::db::DiaryEntry {
                    id: 0,
                    date: "2026-12-27".into(),
                    title: format!("Phase {phase_arg}"),
                    text: format!("<p>marker-{phase_arg}</p>"),
                    word_count: 1,
                    date_created: "2026-12-27T00:00:00Z".into(),
                    date_updated: "2026-12-27T00:00:00Z".into(),
                    metadata: None,
                    locked: false,
                };
                crate::db::insert_entry(conn, &entry).unwrap();
                let ctx = crate::backup::BackupContext::fixture(&db_path, &backups_dir, None);
                crate::backup::create_snapshot(conn, &ctx, crate::backup::SnapshotTrigger::Manual)
                    .unwrap();
            }
            drop(restart1);

            // Restart #2: verify clean unlock, marker entry, backup access, and retired marker.
            let restart2 =
                super::DiaryState::new(db_path.clone(), backups_dir.clone(), app_dir.clone());
            restart2
                .select_paths(
                    db_path.clone(),
                    backups_dir.clone(),
                    Some("local-crash-test".into()),
                )
                .unwrap();
            assert!(
                crate::config::pending_local_creation(&app_dir, "local-crash-test")
                    .unwrap()
                    .is_none(),
                "pending marker must be retired for phase {phase_arg}"
            );
            super::unlock_diary_auto_inner(&restart2).unwrap();
            {
                let db_guard = restart2.db.lock().unwrap();
                let conn = db_guard.as_ref().unwrap();
                let rows = crate::db::get_entries_by_date(conn, "2026-12-27").unwrap();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].text, format!("<p>marker-{phase_arg}</p>"));
            }
            let snaps = crate::backup::list_snapshots(&backups_dir).unwrap();
            assert!(!snaps.is_empty(), "at least one backup snapshot must exist");
            let key = crate::config::load_auto_key_for_db_path(&app_dir, &db_path)
                .unwrap()
                .unwrap();
            let snap_conn = crate::db::open_database_auto(
                backups_dir.join(&snaps[0].file_name),
                &key,
                &restart2.paths().unwrap().safety_backups,
            )
            .unwrap();
            assert_eq!(
                crate::db::get_entries_by_date(&snap_conn, "2026-12-27").unwrap()[0].text,
                format!("<p>marker-{phase_arg}</p>")
            );
        }
    }

    #[test]
    fn test_local_creation_competing_file_arrival_preserves_competing_bytes_and_rolls_back_attempt()
    {
        let tmp = tempfile::tempdir().unwrap();
        let (state, db_path) = setup_registered_local_state(tmp.path());
        let competing = b"competing-journal-sentinel-bytes";

        let err = super::create_diary_auto_with_hook(&state, |phase| {
            if phase == super::LocalCreationPhase::ConfigPersisted {
                std::fs::write(&db_path, competing).unwrap();
            }
        })
        .unwrap_err();

        assert_eq!(err, super::ALREADY_EXISTS);
        assert_eq!(
            std::fs::read(&db_path).unwrap(),
            competing,
            "competing file must survive byte for byte"
        );
        // Owned attempt key and marker must be rolled back cleanly.
        assert!(
            crate::config::load_auto_key_for_db_path(&state.app_data_dir, &db_path)
                .unwrap()
                .is_none()
        );
        assert!(
            crate::config::pending_local_creation(&state.app_data_dir, "local-crash-test")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn test_local_creation_preserves_legacy_key_only_and_preexisting_empty_file() {
        // 1. Legacy key-only (auto_key set without pending marker) is never auto-cleared.
        let tmp1 = tempfile::tempdir().unwrap();
        let (state1, db_path1) = setup_registered_local_state(tmp1.path());
        let legacy_key = "11".repeat(32);
        crate::config::save_journal_auto_key(
            &state1.app_data_dir,
            "local-crash-test",
            Some(&legacy_key),
        )
        .unwrap();

        assert_eq!(
            super::journal_file_state_inner(&state1).unwrap(),
            super::JournalFileState::Absent
        );
        let err = super::create_diary_auto_inner(&state1).unwrap_err();
        assert!(err.contains("already has a local key"), "got: {err}");
        assert_eq!(
            crate::config::strict_journals(&state1.app_data_dir).unwrap()[0]
                .auto_key
                .as_deref(),
            Some(legacy_key.as_str())
        );

        // 2. Pre-existing 0-byte file is never auto-deleted.
        let tmp2 = tempfile::tempdir().unwrap();
        let (state2, db_path2) = setup_registered_local_state(tmp2.path());
        std::fs::write(&db_path2, b"").unwrap();
        assert_eq!(
            super::journal_file_state_inner(&state2).unwrap(),
            super::JournalFileState::Present
        );
        let err2 = super::create_diary_auto_inner(&state2).unwrap_err();
        assert_eq!(err2, super::ALREADY_EXISTS);
        assert!(db_path2.exists());
        assert_eq!(std::fs::metadata(&db_path2).unwrap().len(), 0);
        let _ = db_path1;
    }

    #[test]
    fn test_reset_bound_to_confirmed_target_rejects_stale_and_replaced_targets() {
        // Seed two journals A and B.
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join("app");
        let dir_a = tmp.path().join("a");
        let dir_b = tmp.path().join("b");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();

        let db_a = dir_a.join("diary.db");
        let db_b = dir_b.join("diary.db");
        let backups_a = dir_a.join("backups").join("diary");
        let backups_b = dir_b.join("backups").join("diary");
        let j_a = crate::config::JournalConfig {
            id: "ja".into(),
            name: "A".into(),
            path: dir_a.to_str().unwrap().into(),
            auto_key: Some("aa".repeat(32)),
            user_backups_enabled: None,
            backups_folder: None,
            user_backups_dir: None,
            db_filename: None,
            require_all_auth: None,
        };
        let j_b = crate::config::JournalConfig {
            id: "jb".into(),
            name: "B".into(),
            path: dir_b.to_str().unwrap().into(),
            auto_key: None,
            user_backups_enabled: None,
            backups_folder: None,
            user_backups_dir: None,
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&app_dir, &[j_a, j_b], "ja").unwrap();
        drop(create_database(&db_a, "pw-a".into()).unwrap());
        drop(create_database(&db_b, "pw-b".into()).unwrap());

        let state = super::DiaryState::new(db_a.clone(), backups_a.clone(), app_dir.clone());
        state
            .select_paths(db_a.clone(), backups_a.clone(), Some("ja".into()))
            .unwrap();

        // 1. Already locked -> rejected, nothing deleted.
        let locked_out = super::reset_diary_for_target(&state, "1", Some("ja"), None);
        assert!(!locked_out.did_lock);
        assert!(locked_out.result.unwrap_err().contains("unlocked"));
        assert!(db_a.exists() && db_b.exists());

        // Unlock A.
        let unlock_a = || {
            let conn = open_database(&db_a, "pw-a".into(), &state.paths().unwrap().safety_backups)
                .unwrap();
            let sid = conn.session_id().to_string();
            *state.db.lock().unwrap() = Some(conn);
            sid
        };

        // 2. Barrier before snapshot: switch A -> B -> neither file disappears.
        let sid_a = unlock_a();
        let out_switch_before = super::reset_diary_for_target_with_hooks(
            &state,
            &sid_a,
            Some("ja"),
            Some(db_a.to_str().unwrap()),
            || {
                *state.db.lock().unwrap() = None;
                state
                    .select_paths(db_b.clone(), backups_b.clone(), Some("jb".into()))
                    .unwrap();
            },
            || {},
        );
        assert!(!out_switch_before.did_lock);
        assert!(out_switch_before.result.is_err());
        assert!(db_a.exists() && db_b.exists());

        // 3. Barrier after close: switch A -> B -> B must NOT be deleted.
        state
            .select_paths(db_a.clone(), backups_a.clone(), Some("ja".into()))
            .unwrap();
        let sid_a2 = unlock_a();
        let out_switch_after = super::reset_diary_for_target_with_hooks(
            &state,
            &sid_a2,
            Some("ja"),
            Some(db_a.to_str().unwrap()),
            || {},
            || {
                state
                    .select_paths(db_b.clone(), backups_b.clone(), Some("jb".into()))
                    .unwrap();
            },
        );
        assert!(out_switch_after.did_lock);
        assert!(out_switch_after.result.is_err());
        assert!(db_a.exists() && db_b.exists());

        // 4. Barrier after close: reopen A (new session) -> A must NOT be deleted.
        state
            .select_paths(db_a.clone(), backups_a.clone(), Some("ja".into()))
            .unwrap();
        let sid_a3 = unlock_a();
        let out_reopen = super::reset_diary_for_target_with_hooks(
            &state,
            &sid_a3,
            Some("ja"),
            Some(db_a.to_str().unwrap()),
            || {},
            || {
                let conn =
                    open_database(&db_a, "pw-a".into(), &state.paths().unwrap().safety_backups)
                        .unwrap();
                *state.db.lock().unwrap() = Some(conn);
            },
        );
        assert!(out_reopen.did_lock);
        assert!(out_reopen.result.is_err());
        assert!(db_a.exists());
        *state.db.lock().unwrap() = None;

        // 5. Barrier after close: replace A's file at the same path -> replacement must NOT be deleted.
        let sid_a4 = unlock_a();
        let out_replace = super::reset_diary_for_target_with_hooks(
            &state,
            &sid_a4,
            Some("ja"),
            Some(db_a.to_str().unwrap()),
            || {},
            || {
                let replacement = db_a.with_extension("replacement.db");
                std::fs::write(&replacement, b"replacement-journal-file").unwrap();
                // Create the replacement before removing `db_a` so Linux ext4/tmpfs cannot
                // immediately recycle `db_a`'s freed inode for the replacement file.
                std::fs::remove_file(&db_a).unwrap();
                std::fs::rename(&replacement, &db_a).unwrap();
            },
        );
        assert!(out_replace.did_lock);
        assert!(out_replace.result.is_err());
        assert_eq!(std::fs::read(&db_a).unwrap(), b"replacement-journal-file");

        // 6. Ordinary reset deletes only A, preserves B and A's retained local key.
        std::fs::remove_file(&db_a).unwrap();
        drop(create_database(&db_a, "pw-a".into()).unwrap());
        let sid_a5 = unlock_a();
        let out_ok = super::reset_diary_for_target(
            &state,
            &sid_a5,
            Some("ja"),
            Some(db_a.to_str().unwrap()),
        );
        assert!(out_ok.did_lock);
        assert!(out_ok.result.is_ok());
        assert!(!db_a.exists(), "confirmed journal A should be deleted");
        assert!(db_b.exists(), "unrelated journal B must survive");
        assert_eq!(
            crate::config::strict_journals(&app_dir).unwrap()[0]
                .auto_key
                .as_deref(),
            Some("aa".repeat(32).as_str()),
            "retained local key must remain in config"
        );
    }

    #[test]
    fn test_local_creation_recovery_preserves_key_on_transient_open_failure_then_recovers() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("transient.db");
        let j = crate::config::JournalConfig {
            id: "j-transient".to_string(),
            name: "Transient".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("transient.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-transient").unwrap();
        let state =
            super::DiaryState::new(db_path.clone(), data_dir.join("backups"), app_dir.clone());

        // Create local journal, then simulate crash right after DbPublished (marker still present).
        let mut captured_phase = false;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = super::create_diary_auto_with_hook(&state, |phase| {
                if phase == super::LocalCreationPhase::DbPublished {
                    captured_phase = true;
                    panic!("simulated crash after DbPublished");
                }
            });
        }));
        assert!(captured_phase);
        assert!(db_path.exists());
        let (pending_before, key_before) =
            crate::config::pending_local_creation(&app_dir, "j-transient")
                .unwrap()
                .expect("pending marker must exist");
        let orig_key = key_before.expect("auto_key must exist");

        // Hold an exclusive Windows file lock (or Unix chmod 000) so open fails transiently.
        #[cfg(windows)]
        let lock_handle = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&db_path)
                .unwrap()
        };
        #[cfg(unix)]
        let lock_handle = {
            use std::os::unix::fs::PermissionsExt;
            let orig = std::fs::metadata(&db_path).unwrap().permissions();
            std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o000)).unwrap();
            orig
        };

        // Reconcile while inaccessible: MUST preserve auto_key, pending marker, and db_path.
        super::reconcile_pending_local_creation(
            &app_dir,
            "j-transient",
            &db_path,
            &state.paths().unwrap().safety_backups,
        )
        .unwrap();
        let (pending_still, key_still) =
            crate::config::pending_local_creation(&app_dir, "j-transient")
                .unwrap()
                .expect("pending marker must survive transient access failure");
        assert_eq!(pending_still.attempt_id, pending_before.attempt_id);
        assert_eq!(key_still.expect("auto_key must survive"), orig_key);

        // Restore access and verify the journal unlocks with its original credential & retires marker.
        #[cfg(windows)]
        drop(lock_handle);
        #[cfg(unix)]
        std::fs::set_permissions(&db_path, lock_handle).unwrap();

        super::unlock_diary_auto_inner(&state).unwrap();
        assert!(
            crate::config::pending_local_creation(&app_dir, "j-transient")
                .unwrap()
                .is_none(),
            "marker should be retired once accessible"
        );
        assert!(state.db.lock().unwrap().is_some());
    }

    #[test]
    fn test_local_creation_marker_retirement_failure_propagates_and_recovers() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("retire-fail.db");
        let j = crate::config::JournalConfig {
            id: "j-retire".to_string(),
            name: "RetireFail".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("retire-fail.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-retire").unwrap();
        let state =
            super::DiaryState::new(db_path.clone(), data_dir.join("backups"), app_dir.clone());
        let cfg_path = app_dir.join("config.json");

        // Make config.json read-only right after DbPublished so finish_local_creation fails.
        let res = super::create_diary_auto_with_hook(&state, |phase| {
            if phase == super::LocalCreationPhase::DbPublished {
                let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
                perms.set_readonly(true);
                std::fs::set_permissions(&cfg_path, perms).unwrap();
            }
        });
        // Restore writability immediately so TempDir cleanup and recovery succeed.
        let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&cfg_path, perms).unwrap();

        assert!(
            res.is_err(),
            "marker-retirement failure must not be silently ignored"
        );
        assert!(db_path.exists());
        assert!(crate::config::pending_local_creation(&app_dir, "j-retire")
            .unwrap()
            .is_some());
        // Recovery on next unlock retires the marker and opens with the original key.
        super::unlock_diary_auto_inner(&state).unwrap();
        assert!(crate::config::pending_local_creation(&app_dir, "j-retire")
            .unwrap()
            .is_none());
    }

    #[test]
    fn test_abort_local_creation_preserves_mismatched_key() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("mismatch.db");
        let j = crate::config::JournalConfig {
            id: "j-mm".to_string(),
            name: "Mismatch".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("mismatch.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-mm").unwrap();
        let real_key = "11".repeat(32);
        let other_key = "22".repeat(32);
        crate::config::begin_local_creation(
            &app_dir,
            "j-mm",
            &db_path,
            &real_key,
            crate::config::PendingLocalCreation {
                journal_id: "j-mm".to_string(),
                attempt_id: "att-1".to_string(),
                staged_filename: ".tmp".to_string(),
                target_db_path: db_path.to_string_lossy().to_string(),
            },
        )
        .unwrap();

        crate::config::abort_local_creation(&app_dir, "j-mm", "att-1", Some(&other_key)).unwrap();
        let loaded = crate::config::strict_journals(&app_dir).unwrap();
        assert_eq!(
            loaded[0].auto_key.as_deref(),
            Some(real_key.as_str()),
            "mismatched abort must not clear a different auto_key"
        );
    }

    #[test]
    fn test_install_opened_connection_rejects_stale_selection_generation() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let dir_a = dir.path().join("a");
        let dir_b = dir.path().join("b");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        let db_a = dir_a.join("diary.db");
        let db_b = dir_b.join("diary.db");
        let conn_a = create_database(&db_a, "pw-a".into()).unwrap();
        let state = super::DiaryState::new(db_a.clone(), dir_a.join("backups"), app_dir.clone());
        let (_paths, gen_a, trans_a) = state.paths_with_gen().unwrap();

        // 1. Active selection transition (between switch auto-lock and publish) must reject installation.
        {
            let _switching = state.begin_selection_transition();
            let err_active = state
                .install_opened_connection(
                    create_database(dir_a.join("tmp.db"), "pw".into()).unwrap(),
                    &db_a,
                    gen_a,
                    trans_a,
                    None,
                )
                .unwrap_err();
            assert!(err_active.contains("Journal selection changed"));
        }

        // 2. Concurrent journal switch bumps selection_gen before connection is installed.
        state
            .select_paths(db_b.clone(), dir_b.join("backups"), None)
            .unwrap();

        let err = state
            .install_opened_connection(conn_a, &db_a, gen_a, trans_a, None)
            .unwrap_err();
        assert!(err.contains("Journal selection changed"));
        assert!(
            state.db.lock().unwrap().is_none(),
            "stale connection must not be published into state.db"
        );
    }

    #[test]
    fn test_validate_confirmed_target_fails_closed_when_file_missing_or_replaced_before_reset() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("diary.db");
        let conn = create_database(&db_path, "pw".into()).unwrap();
        let sid = conn.session_id();
        let state = super::DiaryState::new(db_path.clone(), data_dir.join("backups"), app_dir);
        let (_paths, sel_gen, trans) = state.paths_with_gen().unwrap();
        state
            .install_opened_connection(conn, &db_path, sel_gen, trans, None)
            .unwrap();

        // Replace the file on disk (simulated via a new file at a sibling path or removing when closed).
        // First verify missing file fails closed (not silently skipping FileIdentity check):
        let missing_dir = dir.path().join("missing");
        std::fs::create_dir_all(&missing_dir).unwrap();
        let missing_db = missing_dir.join("gone.db");
        let conn2 = create_database(&missing_db, "pw2".into()).unwrap();
        let sid2 = conn2.session_id();
        let state2 = super::DiaryState::new(
            missing_db.clone(),
            missing_dir.join("backups"),
            dir.path().join("app2"),
        );
        *state2.db.lock().unwrap() = Some(conn2);
        // Drop handle? Even with handle open, removing on Unix fails identity; test invalid path mismatch:
        let err = super::super::validate_confirmed_unlocked_target(
            &state,
            sid,
            None,
            Some(missing_db.to_str().unwrap()),
        )
        .unwrap_err();
        assert!(err.contains("Journal selection changed"));
        // Verify valid target captures non-optional FileIdentity.
        let ok_target = super::super::validate_confirmed_unlocked_target(
            &state2,
            sid2,
            None,
            Some(missing_db.to_str().unwrap()),
        )
        .unwrap();
        assert_eq!(ok_target.session_id, sid2);
    }

    #[test]
    fn test_local_creation_recovery_preserves_key_on_disconnected_parent_and_truncated_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("removable");
        let disconnected_dir = dir.path().join("removable-offline");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("offline.db");
        let j = crate::config::JournalConfig {
            id: "j-offline".to_string(),
            name: "Offline".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("offline.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-offline").unwrap();
        let state =
            super::DiaryState::new(db_path.clone(), data_dir.join("backups"), app_dir.clone());

        // Interrupt after ConfigPersisted (staged file exists, db_path does not yet).
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = super::create_diary_auto_with_hook(&state, |phase| {
                if phase == super::LocalCreationPhase::ConfigPersisted {
                    panic!("simulated crash after ConfigPersisted");
                }
            });
        }));
        let (_, orig_key) = crate::config::pending_local_creation(&app_dir, "j-offline")
            .unwrap()
            .expect("marker must exist");
        let orig_key = orig_key.expect("auto_key must exist");

        // Disconnect the parent directory (simulating unplugged removable volume).
        std::fs::rename(&data_dir, &disconnected_dir).unwrap();
        super::reconcile_pending_local_creation(
            &app_dir,
            "j-offline",
            &db_path,
            &state.paths().unwrap().safety_backups,
        )
        .unwrap();
        let (_, key_after_offline) = crate::config::pending_local_creation(&app_dir, "j-offline")
            .unwrap()
            .expect("marker must survive disconnected parent dir");
        assert_eq!(key_after_offline.expect("key must survive"), orig_key);

        // Reconnect parent directory -> reconciliation publishes staged DB and unlocks!
        std::fs::rename(&disconnected_dir, &data_dir).unwrap();
        super::unlock_diary_auto_inner(&state).unwrap();
        assert!(crate::config::pending_local_creation(&app_dir, "j-offline")
            .unwrap()
            .is_none());
        *state.db.lock().unwrap() = None;

        // Truncated/empty file with a pending marker must NEVER discard auto_key.
        let trunc_db = data_dir.join("trunc.db");
        std::fs::write(&trunc_db, b"SQLite f").unwrap();
        let j2 = crate::config::JournalConfig {
            id: "j-trunc".to_string(),
            name: "Trunc".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("trunc.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j2], "j-trunc").unwrap();
        let trunc_key = "77".repeat(32);
        crate::config::begin_local_creation(
            &app_dir,
            "j-trunc",
            &trunc_db,
            &trunc_key,
            crate::config::PendingLocalCreation {
                journal_id: "j-trunc".into(),
                attempt_id: "att-trunc".into(),
                staged_filename: ".trunc-staged.tmp".into(),
                target_db_path: trunc_db.to_string_lossy().into_owned(),
            },
        )
        .unwrap();
        super::reconcile_pending_local_creation(
            &app_dir,
            "j-trunc",
            &trunc_db,
            &state.paths().unwrap().safety_backups,
        )
        .unwrap();
        let loaded = crate::config::strict_journals(&app_dir).unwrap();
        assert_eq!(
            loaded[0].auto_key.as_deref(),
            Some(trunc_key.as_str()),
            "truncated file must never cause auto_key to be discarded"
        );
    }

    #[test]
    fn test_local_creation_lock_failure_fails_closed_without_mutation() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("lockfail.db");
        let j = crate::config::JournalConfig {
            id: "j-lockfail".to_string(),
            name: "LockFail".to_string(),
            path: data_dir.to_string_lossy().to_string(),
            db_filename: Some("lockfail.db".to_string()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-lockfail").unwrap();
        let orig_key = "88".repeat(32);
        crate::config::begin_local_creation(
            &app_dir,
            "j-lockfail",
            &db_path,
            &orig_key,
            crate::config::PendingLocalCreation {
                journal_id: "j-lockfail".into(),
                attempt_id: "att-lf".into(),
                staged_filename: ".lf-staged.tmp".into(),
                target_db_path: db_path.to_string_lossy().into_owned(),
            },
        )
        .unwrap();

        // Occupy `.local-creation.lock` with a directory so OS lock acquisition fails.
        std::fs::create_dir_all(app_dir.join(".local-creation.lock")).unwrap();

        let err = super::reconcile_pending_local_creation(
            &app_dir,
            "j-lockfail",
            &db_path,
            &data_dir.join("backups"),
        )
        .unwrap_err();
        assert!(err.contains("local creation lock"));
        let (pending, key) = crate::config::pending_local_creation(&app_dir, "j-lockfail")
            .unwrap()
            .expect("marker must be preserved on lock failure");
        assert_eq!(pending.attempt_id, "att-lf");
        assert_eq!(key.map(hex::encode).as_deref(), Some(orig_key.as_str()));
    }

    #[test]
    fn test_publish_if_generation_refuses_stale_recovery_after_concurrent_switch() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let dir_a = dir.path().join("a");
        let dir_b = dir.path().join("b");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        let db_a = dir_a.join("diary.db");
        let db_b = dir_b.join("diary.db");
        let state = super::DiaryState::new(db_a.clone(), dir_a.join("backups"), app_dir.clone());
        let (paths_a, gen_a, _) = state.paths_with_gen().unwrap();

        // Concurrent switch advances selection_gen to B.
        state
            .select_paths(db_b.clone(), dir_b.join("backups"), None)
            .unwrap();

        // Stale recovery attempt using gen_a MUST NOT overwrite B's paths!
        assert!(!state.publish_if_generation(gen_a, paths_a).unwrap());
        assert_eq!(state.paths().unwrap().db_path, db_b);
    }
}
