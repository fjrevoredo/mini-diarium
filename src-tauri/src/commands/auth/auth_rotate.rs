//! Master-key rotation command.
//!
//! Core (`mini_diarium_core::auth::rotate_master_key`) owns the rotation: proof, re-encryption,
//! slot re-wrap, and the one transaction. This module owns the IPC shape: the session
//! binding, the key-file read, the device-key read from `config.json`, the safety snapshot,
//! and the fixed log line.

use log::{info, warn};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use super::{with_same_session_mut, with_unlocked_db, DiaryState};
use crate::auth::{RotationMaterial, RotationReport};
use crate::backup::{BackupContext, SnapshotTrigger};
use crate::commands::run_blocking;
use crate::db::DatabaseConnection;

pub(crate) const ERR_ROTATION_JOURNAL_CHANGED: &str =
    "The journal changed before the encryption key was replaced. Try again.";

/// Refusal when the safety snapshot before a rotation cannot be created. A contract string:
/// the frontend's `mapTauriError` matches its start (`errors.rotationSnapshotFailed`).
pub(crate) const ERR_ROTATION_SNAPSHOT_FAILED: &str = "The safety backup could not be created, so the encryption key was not replaced. Check free space in the app data folder and try again.";

fn capture_session_id(state: &DiaryState) -> Result<u64, String> {
    with_unlocked_db(state, |db| Ok(db.session_id()))
}

/// Reads the device key of the open session's journal, matched by its database path.
///
/// Call it only while the `db` guard is held (see `auth_replace`): under that guard
/// `state.db_path` is the open session's path.
fn session_auto_key(state: &DiaryState) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
    let db_path = state.paths()?.db_path;
    crate::config::load_auto_key_for_db_path(&state.app_data_dir, &db_path)
}

/// Takes the safety snapshot that precedes a rotation, from the session's own handle.
///
/// Unlike the best-effort snapshots of other destructive commands, a failure here refuses
/// the rotation: the rotation rewrites every encrypted value in place, and an older snapshot
/// is the only copy that keeps the previous key. The caller holds the `backup_ops` and `db`
/// guards, so the snapshot and the rotation act on one session.
fn take_rotation_snapshot(
    state: &DiaryState,
    db: &DatabaseConnection,
    protected: &[&str],
) -> Result<(), String> {
    let paths = state.paths()?;
    let safety = crate::backup::SafetyBackupsDir::from_path(paths.safety_backups);
    let ctx = BackupContext::safety(
        &paths.db_path,
        &safety,
        Some(env!("CARGO_PKG_VERSION")),
        protected,
    );
    crate::backup::create_snapshot(db, &ctx, SnapshotTrigger::destructive("rotate_master_key"))
        .map(|_| ())
        .map_err(|e| {
            warn!("The snapshot before the master-key rotation failed: {}", e);
            if e.contains("Backup disk full") {
                return "Backup disk full".into();
            }
            ERR_ROTATION_SNAPSHOT_FAILED.to_string()
        })
}

/// Rotates the master key of the session `session_id`, captured by the caller before any
/// queued work.
///
/// Order: read the key file (no lock held); then under the `backup_ops` and `db` guards
/// check the session, take the safety snapshot (a failure refuses the rotation), read the
/// device key when the journal has an `auto` slot, and rotate. A device key that cannot be
/// read is passed as absent, and core then refuses a journal that needs it.
pub(crate) fn rotate_master_key_inner(
    session_id: u64,
    password: Option<Zeroizing<String>>,
    key_path: Option<&str>,
    state: &DiaryState,
) -> Result<RotationReport, String> {
    let password = password.filter(|p| !p.is_empty());
    let private_key = match key_path.filter(|p| !p.is_empty()) {
        Some(path) => Some(super::read_private_key_from_file(path)?),
        None => None,
    };
    if password.is_none() && private_key.is_none() {
        // A local-only journal has no credential to type; its device key is the proof.
        let has_credential_slot = with_unlocked_db(state, |db| {
            Ok(crate::db::list_auth_slots(db)?
                .iter()
                .any(|s| s.slot_type != "auto"))
        })?;
        if has_credential_slot {
            return Err(crate::auth::ERR_ROTATION_PASSWORD_REQUIRED.to_string());
        }
    }

    // Same acquisition order as every backup trigger: `backup_ops`, then `db`.
    let _backup_ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let inspected = state
        .inspection
        .lock()
        .map_err(|_| "Journal state lock failed")?
        .as_ref()
        .filter(|open| open.store == crate::backup::StoreKind::Safety)
        .map(|open| open.file_name.clone());
    let protected: Vec<_> = inspected.as_deref().into_iter().collect();
    let report = with_same_session_mut(state, session_id, ERR_ROTATION_JOURNAL_CHANGED, |db| {
        take_rotation_snapshot(state, db, &protected)?;
        // The device key is read only for a journal that has an `auto` slot.
        let has_auto_slot = crate::db::list_auth_slots(db)?
            .iter()
            .any(|s| s.slot_type == "auto");
        let auto_key = if has_auto_slot {
            session_auto_key(state).ok().flatten()
        } else {
            None
        };
        crate::auth::rotate_master_key(
            db,
            RotationMaterial {
                password,
                private_key,
                auto_key,
            },
        )
    })?;
    // Fixed text only: no key material, path, or credential.
    info!("Master key rotated");
    Ok(report)
}

/// Replaces the master key of the open journal with a new random key.
///
/// The password is needed when the journal has a password; otherwise a registered key file
/// (`key_path`), or, for a local-only journal, nothing (the device key is read from the
/// configuration). `async`: Argon2 and the re-encryption run on the blocking pool, off the
/// WebView event thread (see [`run_blocking`]); a panic there locks the journal.
#[tauri::command]
pub async fn rotate_master_key(
    password: Option<String>,
    key_path: Option<String>,
    app: AppHandle,
) -> Result<RotationReport, String> {
    let password = password.map(Zeroizing::new);
    let session_id = capture_session_id(&app.state::<DiaryState>())?;
    run_blocking(app, move |app| {
        rotate_master_key_inner(
            session_id,
            password,
            key_path.as_deref(),
            &app.state::<DiaryState>(),
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::*;
    use crate::db::{create_database, create_database_auto, open_database};

    fn write_config(state: &DiaryState, db_path: &std::path::Path, auto_key: Option<&[u8; 32]>) {
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        let journal = crate::config::JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "j1".to_string(),
            name: "Journal".to_string(),
            path: db_path.parent().unwrap().to_str().unwrap().to_string(),
            auto_key: auto_key.map(hex::encode),
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&state.app_data_dir, &[journal], "j1").unwrap();
    }

    fn entry() -> crate::db::DiaryEntry {
        crate::db::DiaryEntry {
            id: 0,
            date: "2026-04-01".to_string(),
            title: "Kept".to_string(),
            text: "<p>kept</p>".to_string(),
            word_count: 1,
            date_created: "2026-04-01T00:00:00Z".to_string(),
            date_updated: "2026-04-01T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        }
    }

    fn install(state: &DiaryState, db: crate::db::DatabaseConnection) -> u64 {
        let id = db.session_id();
        *state.db.lock().unwrap() = Some(db);
        id
    }

    fn snapshot_count(backups: &std::path::Path) -> usize {
        crate::backup::list_snapshots(backups)
            .map(|s| s.len())
            .unwrap_or(0)
    }

    fn pw(p: &str) -> Option<Zeroizing<String>> {
        Some(Zeroizing::new(p.to_string()))
    }

    #[test]
    fn test_password_journal_rotates_and_stays_unlocked() {
        let (_fixture, state, db_path, backups_dir) = make_state("rotate_pw");
        write_config(&state, &db_path, None);
        let db = create_database(&db_path, "pw".to_string()).unwrap();
        crate::db::insert_entry(&db, &entry()).unwrap();
        let session = install(&state, db);
        let snapshots_before = snapshot_count(&state.paths().unwrap().safety_backups);

        let report = rotate_master_key_inner(session, pw("pw"), None, &state).unwrap();
        assert_eq!(report.generation, 1);
        assert_eq!(
            snapshot_count(&state.paths().unwrap().safety_backups),
            snapshots_before + 1,
            "a safety snapshot precedes the rotation"
        );

        // Still unlocked, on the same session, reading with the new key.
        with_unlocked_db(&state, |db| {
            assert_eq!(db.session_id(), session);
            assert_eq!(crate::db::get_all_entries(db)?.len(), 1);
            Ok(())
        })
        .unwrap();
        *state.db.lock().unwrap() = None;
        let reopened = open_database(&db_path, "pw".to_string(), &backups_dir).unwrap();
        assert_eq!(
            crate::db::get_all_entries(&reopened).unwrap()[0].title,
            "Kept"
        );
    }

    #[test]
    fn test_wrong_or_missing_password_is_refused_without_change() {
        let (_fixture, state, db_path, _backups_dir) = make_state("rotate_wrong");
        write_config(&state, &db_path, None);
        let session = install(&state, create_database(&db_path, "pw".to_string()).unwrap());

        assert_eq!(
            rotate_master_key_inner(session, pw("nope"), None, &state).unwrap_err(),
            "Incorrect password"
        );
        assert_eq!(
            rotate_master_key_inner(session, None, None, &state).unwrap_err(),
            crate::auth::ERR_ROTATION_PASSWORD_REQUIRED
        );
        with_unlocked_db(&state, |db| {
            assert_eq!(
                crate::db::get_db_setting(db, "master_key_generation"),
                None,
                "nothing was written"
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_keypair_only_journal_needs_a_registered_key_file() {
        let (fixture, state, db_path, backups_dir) = make_state("rotate_keypair");
        write_config(&state, &db_path, None);
        let db = create_database(&db_path, "pw".to_string()).unwrap();
        let kp = crate::auth::generate_keypair().unwrap();
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "Key", public_key).unwrap();
        let (password_slot, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        crate::db::delete_auth_slot(&db, password_slot).unwrap();
        let session = install(&state, db);

        let other = crate::auth::generate_keypair().unwrap();
        let other_path = fixture.path().join("other.key");
        std::fs::write(&other_path, &other.private_key_hex).unwrap();
        assert_eq!(
            rotate_master_key_inner(session, None, other_path.to_str(), &state).unwrap_err(),
            crate::auth::ERR_ROTATION_PROOF
        );

        let key_path = fixture.path().join("mine.key");
        std::fs::write(&key_path, &kp.private_key_hex).unwrap();
        rotate_master_key_inner(session, None, key_path.to_str(), &state).unwrap();
        *state.db.lock().unwrap() = None;
        let mut private_key = [0u8; 32];
        private_key.copy_from_slice(&hex::decode(&kp.private_key_hex).unwrap());
        assert!(crate::db::open_database_with_keypair(&db_path, private_key, &backups_dir).is_ok());
    }

    #[test]
    fn test_local_only_journal_uses_the_configured_device_key() {
        let (_fixture, state, db_path, backups_dir) = make_state("rotate_auto");
        let auto_key = [5u8; 32];
        write_config(&state, &db_path, Some(&auto_key));
        let session = install(&state, create_database_auto(&db_path, &auto_key).unwrap());

        rotate_master_key_inner(session, None, None, &state).unwrap();
        *state.db.lock().unwrap() = None;
        assert!(crate::db::open_database_auto(&db_path, &auto_key, &backups_dir).is_ok());
    }

    #[test]
    fn test_a_changed_session_is_refused() {
        let (_fixture, state, db_path, _backups_dir) = make_state("rotate_changed");
        write_config(&state, &db_path, None);
        let first = install(&state, create_database(&db_path, "pw".to_string()).unwrap());
        // Lock and unlock again: a new session on the same file.
        *state.db.lock().unwrap() = None;
        let backups = state.paths.lock().unwrap().user_backups.clone();
        let second = install(
            &state,
            open_database(&db_path, "pw".to_string(), &backups).unwrap(),
        );
        assert_ne!(first, second);
        let snapshots_before = snapshot_count(&backups);

        assert_eq!(
            rotate_master_key_inner(first, pw("pw"), None, &state).unwrap_err(),
            ERR_ROTATION_JOURNAL_CHANGED
        );
        assert_eq!(
            snapshot_count(&backups),
            snapshots_before,
            "a changed session takes no snapshot"
        );
    }

    #[test]
    fn test_a_failed_snapshot_refuses_the_rotation_and_writes_nothing() {
        let (fixture, state, db_path, _backups_dir) = make_state("rotate_snapshot_fail");
        write_config(&state, &db_path, None);
        let db = create_database(&db_path, "pw".to_string()).unwrap();
        crate::db::insert_entry(&db, &entry()).unwrap();
        let session = install(&state, db);

        // The backups location is a file, so no snapshot can be written there.
        let blocked = fixture.path().join("not-a-folder");
        std::fs::write(&blocked, b"x").unwrap();
        let original = state.paths().unwrap().safety_backups;
        state.paths.lock().unwrap().safety_backups = blocked;

        assert_eq!(
            rotate_master_key_inner(session, pw("pw"), None, &state).unwrap_err(),
            ERR_ROTATION_SNAPSHOT_FAILED
        );
        with_unlocked_db(&state, |db| {
            assert_eq!(
                crate::db::get_db_setting(db, "master_key_generation"),
                None,
                "nothing was written"
            );
            assert_eq!(crate::db::get_all_entries(db)?.len(), 1);
            Ok(())
        })
        .unwrap();

        // With a usable backups folder the same session rotates.
        state.paths.lock().unwrap().safety_backups = original;
        assert_eq!(
            rotate_master_key_inner(session, pw("pw"), None, &state)
                .unwrap()
                .generation,
            1
        );
    }
}
