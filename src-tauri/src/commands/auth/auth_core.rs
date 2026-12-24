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
        let active_id = crate::config::load_active_journal_id(&state.app_data_dir);
        let had_config_flag = active_id
            .as_ref()
            .map(|id| {
                crate::config::load_journals(&state.app_data_dir)
                    .iter()
                    .any(|j| j.id == *id && j.require_all_auth.unwrap_or(false))
            })
            .unwrap_or(false);

        if had_config_flag {
            if let Err(e) = crate::db::set_db_setting(db, "require_all_auth", "true") {
                warn!("Failed to migrate require_all_auth to db_settings: {}", e);
            } else {
                info!("Migrated require_all_auth from config.json to db_settings");
                if let Some(id) = active_id {
                    let _ = crate::config::set_journal_require_all_auth(
                        &state.app_data_dir,
                        &id,
                        false,
                    );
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

    let paths = state.paths()?;
    let (db_path, backups_dir) = (
        paths.db_path,
        crate::backup::SafetyBackupsDir::from_path(paths.safety_backups),
    );

    state.ensure_journal_selected(&db_path)?;
    ensure_file_present(&db_path)?;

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

    let mut db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    *db_state = Some(db_conn);
    drop(db_state);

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

/// Refuses to create a journal unless its folder is reachable and holds no file of that name.
/// Also refuses when the list entry holds a local key: it is the only key of the file that is
/// not there now, and a new journal replaces it.
fn ensure_can_create(state: &DiaryState, db_path: &std::path::Path) -> Result<(), String> {
    state.ensure_journal_selected(db_path)?;
    match JournalFileState::of(db_path) {
        JournalFileState::Absent => {}
        JournalFileState::Present => return Err(ALREADY_EXISTS.to_string()),
        JournalFileState::Unreachable => return Err(UNREACHABLE.to_string()),
    }
    let active_id = crate::config::load_active_journal_id(&state.app_data_dir);
    let has_local_key = crate::config::strict_journals(&state.app_data_dir)?
        .iter()
        .any(|j| active_id.as_deref() == Some(j.id.as_str()) && j.auto_key.is_some());
    if has_local_key {
        return Err("This journal already has a local key".to_string());
    }
    Ok(())
}

/// Runs `create` on a file that this call made. SQLite opens a file that is already there, so
/// without the reservation a journal that appears after the check (for example from a sync
/// client) would get a second key. A failed `create` leaves no file.
fn create_in_new_file(
    db_path: &std::path::Path,
    create: impl FnOnce() -> Result<crate::db::DatabaseConnection, String>,
) -> Result<crate::db::DatabaseConnection, String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(db_path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => ALREADY_EXISTS.to_string(),
            _ => format!("Failed to create the journal file: {e}"),
        })?;
    let created = create();
    if created.is_err() {
        let _ = std::fs::remove_file(db_path);
    }
    created
}

/// Creates a new encrypted diary database
#[tauri::command]
pub fn create_diary(password: String, state: State<DiaryState>) -> Result<(), String> {
    let db_path = state.paths()?.db_path;

    ensure_can_create(&state, &db_path)?;

    // Log the raw cause before it is sanitized for the UI. `create_diary` used to log nothing,
    // so the real reason a journal could not be created never reached anyone — a Flathub user
    // spent two weeks blocked behind a generic "check your permissions" message. Error text
    // only: `db_path` must not appear at Info-and-above (see src-tauri/CLAUDE.md Gotcha #10).
    // `map_err`, not `inspect_err`: the latter is stable only since 1.76 and the MSRV is 1.75.
    let db_conn =
        create_in_new_file(&db_path, || create_database(&db_path, password)).map_err(|e| {
            log::error!("Journal creation failed: {e}");
            e
        })?;

    let mut db_state = state
        .db
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    *db_state = Some(db_conn);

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

/// Reports whether the file of the selected journal is present, absent or not reachable.
///
/// Off the event thread: a network share that is offline can take many seconds to answer.
#[tauri::command]
pub async fn journal_file_state(app: AppHandle) -> Result<JournalFileState, String> {
    super::super::run_blocking(app, |app| {
        let file_state = JournalFileState::of(&app.state::<DiaryState>().paths()?.db_path);
        log::debug!("Journal file state: {file_state:?}");
        Ok(file_state)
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

/// Resets the diary (deletes the database file)
/// WARNING: This permanently deletes all data!
#[tauri::command]
pub async fn reset_diary(app: AppHandle) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        if reset_diary_inner(&state)? {
            super::emit_diary_locked(app, "manual");
        }

        delete_journal_file(&state.paths()?.db_path)?;

        info!("Journal reset");
        Ok(())
    })
    .await
}

fn delete_journal_file(db_path: &std::path::Path) -> Result<(), String> {
    if !db_path.exists() {
        return Err("No journal found to reset".to_string());
    }
    std::fs::remove_file(db_path).map_err(|e| format!("Failed to delete journal: {}", e))
}

/// Returns whether a journal was open.
pub(crate) fn reset_diary_inner(state: &DiaryState) -> Result<bool, String> {
    let _no_jobs = state.jobs.close();
    // Snapshot *before* the lock: locking takes the connection away, and `VACUUM INTO`
    // needs it. This is the last recoverable copy of a journal the user is about to delete.
    crate::commands::backup_triggers::snapshot_before_destructive(state, "reset_diary");

    // Wait for the connection to actually close: `remove_file` in the caller fails on Windows
    // while any handle to `diary.db` is still open.
    let did_lock = super::lock_diary_inner_with(state, super::LockCompletion::AwaitFileRelease)?;
    if did_lock {
        info!("Journal locked");
    }
    Ok(did_lock)
}

/// Creates a new local-only journal (no user password).
///
/// Generates a 32-byte random local key, saves it to the active JournalConfig
/// in config.json, and creates the database with an 'auto' auth slot.
#[tauri::command]
pub fn create_diary_auto(state: State<DiaryState>) -> Result<(), String> {
    create_diary_auto_inner(&state)
}

fn create_diary_auto_inner(state: &DiaryState) -> Result<(), String> {
    let db_path = state.paths()?.db_path;

    ensure_can_create(state, &db_path)?;

    // Generate a 32-byte random local key.
    // Zeroizing<T> auto-zeroizes on drop — ensures memory is wiped even on early return via `?`.
    use rand_core::OsRng;
    use rand_core::RngCore;
    let mut auto_key_bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(auto_key_bytes.as_mut());
    let auto_key_hex = hex::encode(auto_key_bytes.as_ref());

    // Persist the auto key to the active journal's config entry
    let active_id = crate::config::load_active_journal_id(&state.app_data_dir)
        .ok_or("No active journal configured")?;
    crate::config::save_journal_auto_key(&state.app_data_dir, &active_id, Some(&auto_key_hex))?;

    // Create the database. auto_key_bytes drops (and zeroizes) at end of scope regardless of outcome.
    let db_conn = create_in_new_file(&db_path, || create_database_auto(&db_path, &auto_key_bytes))
        .inspect_err(|_| {
            // Roll back config change on failure
            let _ = crate::config::save_journal_auto_key(&state.app_data_dir, &active_id, None);
        })?;
    // auto_key_bytes zeroizes here on drop (Zeroizing<T>)

    let mut db_state = state
        .db
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    *db_state = Some(db_conn);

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
    let paths = state.paths()?;
    let (db_path, backups_dir) = (
        paths.db_path,
        crate::backup::SafetyBackupsDir::from_path(paths.safety_backups),
    );

    state.ensure_journal_selected(&db_path)?;
    ensure_file_present(&db_path)?;

    // Load auto key from config
    let active_id = crate::config::load_active_journal_id(&state.app_data_dir)
        .ok_or("No active journal configured")?;
    let journals = crate::config::load_journals(&state.app_data_dir);
    let auto_key_hex = journals
        .iter()
        .find(|j| j.id == active_id)
        .and_then(|j| j.auto_key.as_deref())
        .ok_or("No local key found for this journal. Has it been set up as local-only?")?
        .to_string();

    // Decode hex → bytes, zeroizing on any exit path
    let auto_key_bytes_vec = Zeroizing::new(
        hex::decode(&auto_key_hex)
            .map_err(|_| "Local key in config is not valid hex".to_string())?,
    );
    if auto_key_bytes_vec.len() != 32 {
        return Err("Local key in config has wrong length".to_string());
    }
    let mut auto_key_bytes = Zeroizing::new([0u8; 32]);
    auto_key_bytes.copy_from_slice(&auto_key_bytes_vec);
    // auto_key_bytes_vec zeroizes here on drop

    let db_conn = open_database_auto(&db_path, &auto_key_bytes, &backups_dir)?;
    // auto_key_bytes zeroizes here on drop

    let mut db_state = state
        .db
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    *db_state = Some(db_conn);
    // The snapshot below re-acquires this lock, so the guard must not outlive this scope.
    drop(db_state);

    info!("Local-only journal unlocked");

    // Post-unlock snapshot. Subject to the dedup and minimum-interval rules, so opening the
    // app to read produces nothing, while a crash-only workflow (never locking, never
    // exiting cleanly) still accumulates snapshots. The pre-migration snapshot that matters
    // most was already taken inside `open_database*`, before `apply_pending` ran.
    crate::commands::backup_triggers::snapshot_after_unlock(&state);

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
        // The folder is reachable and the file is absent, but SQLite cannot open its rollback
        // journal, because a folder has that name.
        let blocked_path = fixture.path().join("blocked.db");
        std::fs::create_dir(fixture.path().join("blocked.db-journal")).unwrap();
        state.paths.lock().unwrap().db_path = blocked_path.clone();
        configure_auto_journal(&state);
        let expected_error = crate::db::create_database_auto(&blocked_path, &[0; 32])
            .err()
            .unwrap();
        let _ = std::fs::remove_file(&blocked_path);

        let error = super::create_diary_auto_inner(&state).unwrap_err();

        assert_eq!(error, expected_error);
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

        let error = super::create_in_new_file(&db_path, || panic!("must not run"))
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
        assert!(super::ensure_can_create(&state, &db_path).is_ok());

        std::fs::write(&db_path, b"test").unwrap();
        assert_eq!(
            super::ensure_can_create(&state, &db_path).unwrap_err(),
            "Journal already exists"
        );
        assert_eq!(
            super::ensure_can_create(&state, &fixture.path().join("unplugged").join("diary.db"))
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

        assert!(super::ensure_can_create(&state, &db_path).is_err());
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
}
