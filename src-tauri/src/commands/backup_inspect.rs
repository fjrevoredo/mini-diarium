//! Looking inside a snapshot without restoring it.
//!
//! The engine and every filesystem call live in `mini_diarium_core::backup::inspect`; this
//! module is the IPC surface and the lifetime of the open snapshot. Two things shape it:
//!
//! 1. **A second open connection with a second key is the sharpest security edge in the
//!    backup work.** The inspection handle is kept in [`DiaryState::inspection`] rather than
//!    in its own managed state, precisely so it is torn down by the same function every lock
//!    path already funnels through (`lock_diary_inner_with`). An invariant enforced by the
//!    call graph beats one enforced by remembering to call a second thing.
//! 2. **A snapshot may need a different credential than the live journal.** After a password
//!    change the snapshot keeps the old wrapped key (finding B-11), so
//!    [`check_backup_credentials`] exists to say so *before* the user is asked to type
//!    anything (scenario UX-3).
//!
//! Nothing here registers a journal, writes to `config.json`, or opens the snapshot for
//! writing.

use log::{info, warn};
use tauri::{AppHandle, Manager};

use super::backup::{BackupRef, LockedStore};
use crate::backup::{
    self, SnapshotCredential, SnapshotCredentialReport, SnapshotEntry, SnapshotEntryDiff,
};
use crate::commands::auth::DiaryState;
use crate::commands::run_blocking;
use crate::db::DatabaseConnection;

/// A snapshot currently open for reading, and which one it is.
pub struct InspectedSnapshot {
    pub journal_key: String,
    pub store: backup::StoreKind,
    pub file_name: String,
    pub db: DatabaseConnection,
    /// The local copy behind `db`, for a backup from a selected folder. After `db`, because the
    /// file is deleted on drop and Windows cannot delete an open file.
    pub staged: Option<backup::external::StagedSnapshot>,
}

/// What the panel needs after a successful open.
///
/// No entry count and no dates: the panel already holds those from the manifest, and
/// re-deriving them here would decrypt the whole snapshot to answer a question already
/// answered.
#[derive(Debug, serde::Serialize)]
pub struct OpenBackupInfo {
    pub file_name: String,
    /// `true` when this snapshot's credentials differ from the live journal's — the UX-3
    /// case, repeated here so a panel that opened without calling
    /// [`check_backup_credentials`] can still explain itself.
    pub credential_differs: bool,
}

/// Fails unless the live journal is unlocked, without holding the lock afterwards.
pub(super) fn require_unlocked(state: &DiaryState) -> Result<(), String> {
    let db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    db_state.as_ref().ok_or("Journal must be unlocked")?;
    Ok(())
}

/// Reads `db_path` and `backups_dir` out of the state. Valid while the journal is locked.
#[cfg(test)]
fn journal_paths(state: &DiaryState) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let paths = state.paths()?;
    let (db_path, backups_dir) = (paths.db_path, paths.user_backups);
    Ok((db_path, backups_dir))
}

/// Says whether a snapshot still accepts the credential the live journal accepts.
///
/// Needs no key: auth-slot rows are plaintext inside an otherwise encrypted journal.
#[tauri::command]
pub async fn check_backup_credentials(
    reference: BackupRef,
    app: AppHandle,
) -> Result<SnapshotCredentialReport, String> {
    run_blocking(app, |app| {
        check_backup_credentials_inner(reference, &app.state::<DiaryState>())
    })
    .await
}

/// The testable core of [`check_backup_credentials`]. See [`open_backup_readonly_inner`].
pub(crate) fn check_backup_credentials_inner(
    reference: impl Into<BackupRef>,
    state: &DiaryState,
) -> Result<SnapshotCredentialReport, String> {
    let reference = reference.into();
    let store = reference.resolve(state)?;
    record_staged_details(&store);
    backup::check_snapshot_credentials(store.dir(), &reference.file_name, &store.paths.db_path)
}

/// The list has no counts for a backup that another device made. The copy is on this device
/// now, so save them.
fn record_staged_details(store: &LockedStore) {
    let Some(read) = &store.external else {
        return;
    };
    let details = backup::external::record_details(&read.store, &read.staged, None, read.op.io());
    if let Err(e) = details {
        warn!("The details of a backup could not be saved: {e}");
    }
}

/// Opens a snapshot read-only and holds it for [`list_backup_entries`].
///
/// Exactly one credential is expected. A local-only journal supplies none and the device key
/// from `config.json` is used, mirroring `unlock_diary_auto`.
///
/// Opening a second snapshot closes the first: one inspection at a time keeps the number of
/// live master keys in the process bounded at two.
///
/// # Why this requires an unlocked journal
///
/// This decrypts diary content, and the pre-auth panel exists so a *locked* screen can report
/// that backups exist — not so it can read them. `verify_backup` and `delete_backup` already
/// take this line for weaker reasons; it applies with far more force to entry text.
///
/// It costs the legitimate user nothing, including in the case this feature was built for.
/// A snapshot that predates a password change needs the old password (finding B-11), but its
/// owner still knows the *current* one: they unlock the journal with today's password and
/// open the snapshot with the old one. The only case that genuinely cannot unlock first is a
/// journal too damaged to open at all, and the answer there is whole-journal restore
/// (Task 4.2), not browsing entries from the lock screen.
#[tauri::command]
pub async fn open_backup_readonly(
    reference: BackupRef,
    password: Option<String>,
    key_path: Option<String>,
    app: AppHandle,
) -> Result<OpenBackupInfo, String> {
    run_blocking(app, |app| {
        open_backup_readonly_inner(reference, password, key_path, &app.state::<DiaryState>())
    })
    .await
}

/// The testable core of [`open_backup_readonly`].
///
/// Split out because a `State<DiaryState>` cannot be constructed outside a running Tauri app,
/// which would leave the guards below — the unlocked check, the one-credential check, and the
/// close-before-open ordering — reachable only by a human clicking. See "testable command
/// cores" in `docs/best-practices/TAURI_BEST_PRACTICES.md`.
pub(crate) fn open_backup_readonly_inner(
    reference: impl Into<BackupRef>,
    password: Option<String>,
    key_path: Option<String>,
    state: &DiaryState,
) -> Result<OpenBackupInfo, String> {
    let reference = reference.into();
    if password.is_some() && key_path.is_some() {
        return Err("Choose one way to open this backup, not two.".to_string());
    }

    let mut store = reference.resolve_unlocked(state)?;
    let file_name = reference.file_name;
    let credential = resolve_credential(password, key_path, state)?;

    // Close any previous inspection *before* opening the next, so a failed open cannot leave
    // two snapshots' keys in memory at once.
    close_inspection(state);

    let db = backup::open_snapshot_file(store.dir(), &file_name, credential)?;
    let credential_differs =
        backup::check_snapshot_credentials(store.dir(), &file_name, &store.paths.db_path)
            .map(|report| report.differs_from_live)
            .unwrap_or(false);

    *state
        .inspection
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())? = Some(InspectedSnapshot {
        journal_key: reference.journal_key,
        store: reference.store,
        file_name: file_name.clone(),
        db,
        staged: store.external.take().map(|read| read.staged),
    });

    // File names are generated stamps, not user text, so this is safe at `info`.
    info!("Opened a backup for inspection: {}", file_name);

    Ok(OpenBackupInfo {
        file_name,
        credential_differs,
    })
}

fn current_inspection<'a>(
    state: &DiaryState,
    inspection: Option<&'a InspectedSnapshot>,
) -> Result<&'a InspectedSnapshot, String> {
    let open = inspection.ok_or("No backup is open for inspection")?;
    if open.journal_key != state.paths()?.journal_key {
        return Err("Journal selection changed".into());
    }
    Ok(open)
}

/// Lists the open snapshot's entries — id, date, title, and a short preview only.
///
/// Requires an unlocked journal for the same reason [`open_backup_readonly`] does. The lock
/// path already closes the inspection, so this is belt-and-braces against a future caller
/// that populates `inspection` by some other route.
#[tauri::command]
pub async fn list_backup_entries(app: AppHandle) -> Result<Vec<SnapshotEntry>, String> {
    super::run_editor_command(app, list_backup_entries_inner).await
}

/// The testable core of [`list_backup_entries`]. See [`open_backup_readonly_inner`].
pub(crate) fn list_backup_entries_inner(state: &DiaryState) -> Result<Vec<SnapshotEntry>, String> {
    require_unlocked(state)?;

    let inspection = state
        .inspection
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let open = current_inspection(state, inspection.as_ref())?;
    backup::list_snapshot_entries(&open.db)
}

/// Lists the open snapshot's entries alongside their status against the live journal —
/// missing, shorter, or already present (scenario UX-4). Matched by date + title, since entry
/// ids are not stable across databases.
///
/// Requires an unlocked journal for the same reason [`list_backup_entries`] does — plus this
/// one additionally needs live entry content (word counts) to compare against, not just the
/// snapshot's.
#[tauri::command]
pub async fn list_backup_entries_with_status(
    app: AppHandle,
) -> Result<Vec<SnapshotEntryDiff>, String> {
    super::run_editor_command(app, list_backup_entries_with_status_inner).await
}

/// The testable core of [`list_backup_entries_with_status`]. See
/// [`open_backup_readonly_inner`].
pub(crate) fn list_backup_entries_with_status_inner(
    state: &DiaryState,
) -> Result<Vec<SnapshotEntryDiff>, String> {
    with_inspected_databases(state, backup::list_snapshot_entries_with_status)
}

fn with_inspected_databases<T>(
    state: &DiaryState,
    action: impl FnOnce(&DatabaseConnection, &DatabaseConnection) -> Result<T, String>,
) -> Result<T, String> {
    // Inspection locked before `db`, matching the ordering `restore_backup_inner` uses
    // (`close_inspection` runs before it locks `db`) — both this command and that one hold
    // both locks in the same order, so neither can deadlock against the other.
    let inspection = state
        .inspection
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let open = current_inspection(state, inspection.as_ref())?;

    let db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let live_db = db_state.as_ref().ok_or("Journal must be unlocked")?;

    action(&open.db, live_db)
}

/// What one call to [`restore_entries_from_backup`] did.
#[derive(Debug, serde::Serialize)]
pub struct RestoreEntriesSummary {
    /// How many of the requested entries were added. Always `restored_ids.len()`.
    pub added_count: usize,
    /// Snapshot ids of the entries that were added.
    pub restored_ids: Vec<i64>,
    /// Snapshot id of the entry that stopped the restore. The requested entries after it
    /// were not tried.
    pub failed_entry_id: Option<i64>,
    /// Why that entry failed.
    pub error: Option<String>,
}

/// Copies the selected entries out of the open snapshot and into the live journal.
///
/// Never overwrites: each restored entry is a fresh row, added alongside whatever the live
/// journal already holds on that date (scenario UX-5), never replacing it. Image references
/// are resolved against the snapshot's own image store before the text ever reaches the live
/// database (see the core module doc), and tags are restored by decrypted name. Nothing here
/// writes a file — every intermediate value lives in memory only.
///
/// When one entry fails, the restore stops there and still returns `Ok`: the summary names
/// the entries that were added and the one that failed, so the UI can refresh the added
/// dates and keep only the not-restored entries selected. `Err` means nothing was added.
///
/// Requires an unlocked journal and an open inspection, the same requirements
/// [`list_backup_entries_with_status`] has: this reads full entry content from the snapshot,
/// not the preview-only fields that cross the IPC boundary elsewhere in this module.
///
/// `async`: decrypting and re-encrypting each entry's attachments runs off the WebView event
/// thread (see [`run_blocking`]). The journal and inspection mutexes are still held for the
/// whole batch, so a lock request waits until the batch ends.
#[tauri::command]
pub async fn restore_entries_from_backup(
    entry_ids: Vec<i64>,
    app: AppHandle,
) -> Result<RestoreEntriesSummary, String> {
    run_blocking(app, move |app| {
        restore_entries_from_backup_inner(entry_ids, &app.state::<DiaryState>())
    })
    .await
}

/// The testable core of [`restore_entries_from_backup`]. See [`open_backup_readonly_inner`].
pub(crate) fn restore_entries_from_backup_inner(
    entry_ids: Vec<i64>,
    state: &DiaryState,
) -> Result<RestoreEntriesSummary, String> {
    if entry_ids.is_empty() {
        return Err("Select at least one entry to restore.".to_string());
    }

    let outcome = with_inspected_databases(state, |snapshot, live| {
        backup::restore_entries_from_snapshot(live, snapshot, &entry_ids)
    })?;

    let added_count = outcome.restored_ids.len();
    info!("Entries restored from a backup: {added_count}");
    let (failed_entry_id, error) = match outcome.failed {
        Some(failed) => {
            // The id only. The error and the entry's title can carry user content.
            warn!(
                "Restore from a backup stopped at snapshot entry {}",
                failed.entry_id
            );
            (Some(failed.entry_id), Some(failed.error))
        }
        None => (None, None),
    };
    Ok(RestoreEntriesSummary {
        added_count,
        restored_ids: outcome.restored_ids,
        failed_entry_id,
        error,
    })
}

/// Closes the open snapshot, zeroizing its master key. Closing nothing is not an error.
///
/// `async`: the teardown waits on the `inspection` mutex, which a running
/// [`restore_entries_from_backup`] batch holds until it ends. Waiting here keeps that wait
/// off the WebView event thread (see [`run_blocking`]).
#[tauri::command]
pub async fn close_backup(app: AppHandle) -> Result<(), String> {
    run_blocking(app, |app| {
        close_inspection(&app.state::<DiaryState>());
        Ok(())
    })
    .await
}

/// Drops any open inspection connection.
///
/// Deliberately infallible and callable from a teardown path: a poisoned lock must not leave
/// a decrypted snapshot open, and there is nothing useful for a lock handler to do with an
/// error anyway. Called from `lock_diary_inner_with`, which every lock path — the idle timer,
/// the OS session-lock listener, focus loss, journal switch, and app exit — funnels through.
pub(crate) fn close_inspection(state: &DiaryState) {
    let taken = match state.inspection.lock() {
        Ok(mut guard) => guard.take(),
        // A poisoned mutex still yields the value; dropping it is the whole point here.
        Err(poisoned) => poisoned.into_inner().take(),
    };
    // `None` is a consistent value, so the next inspection may use the mutex again.
    // Why the allow: `.clippy.toml` says MSRV 1.75, but tauri 2.12 already needs Rust 1.90,
    // and `clear_poison` is stable since 1.77.
    #[allow(clippy::incompatible_msrv)]
    state.inspection.clear_poison();
    if taken.is_some() {
        info!("Closed the backup opened for inspection");
    }
}

fn resolve_credential(
    password: Option<String>,
    key_path: Option<String>,
    state: &DiaryState,
) -> Result<SnapshotCredential, String> {
    if let Some(password) = password {
        if password.is_empty() {
            return Err("Enter the password this backup was taken with.".to_string());
        }
        return Ok(SnapshotCredential::Password(password));
    }

    if let Some(key_path) = key_path {
        let private_key = crate::commands::auth::read_private_key_from_file(&key_path)?;
        return Ok(SnapshotCredential::PrivateKey(*private_key));
    }

    // No credential supplied: the local-only case. The device key lives in `config.json`
    // beside the journal registration, exactly as `unlock_diary_auto` reads it.
    Ok(SnapshotCredential::AutoKey(load_auto_key(state)?))
}

fn load_auto_key(state: &DiaryState) -> Result<[u8; 32], String> {
    let active_id = state
        .paths()?
        .journal_id
        .ok_or("No active journal configured")?;
    let journals = crate::config::load_journals(&state.app_data_dir);
    let auto_key_hex = journals
        .iter()
        .find(|journal| journal.id == active_id)
        .and_then(|journal| journal.auto_key.as_deref())
        .ok_or("Enter the password this backup was taken with.")?;

    let mut auto_key = [0u8; 32];
    hex::decode_to_slice(auto_key_hex, &mut auto_key)
        .map_err(|_| "This device's key could not be read.".to_string())?;
    Ok(auto_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::auth::test_helpers::make_state;
    use crate::db::{insert_entry, test_password_journal, DiaryEntry};

    fn entry(title: &str) -> DiaryEntry {
        DiaryEntry {
            id: 0,
            date: "2024-01-15".to_string(),
            title: title.to_string(),
            text: "<p>body text</p>".to_string(),
            word_count: 2,
            date_created: "2024-01-15T00:00:00Z".to_string(),
            date_updated: "2024-01-15T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        }
    }

    #[test]
    fn inspection_requires_an_active_journal_for_device_credentials() {
        let (_fixture, state, _, _) = make_state("no_auto_key");
        assert!(matches!(load_auto_key(&state), Err(e) if e == "No active journal configured"));
    }

    /// A state with a real journal, one entry, and one snapshot taken from it.
    fn state_with_snapshot(
        name: &str,
    ) -> (
        crate::commands::auth::test_helpers::TestFixture,
        DiaryState,
        String,
    ) {
        let (fixture, state, db_path, backups_dir) = make_state(name);

        let db = test_password_journal(&db_path);
        insert_entry(&db, &entry("Inspected")).unwrap();
        backup::create_snapshot(
            &db,
            &backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.0.0-test")),
            backup::SnapshotTrigger::Manual,
        )
        .unwrap();
        drop(db);

        let file_name = backup::list_snapshots(&backups_dir).unwrap()[0]
            .file_name
            .clone();
        (fixture, state, file_name)
    }

    /// Puts the live journal into `state` so the unlocked-only commands are reachable.
    fn unlock(state: &DiaryState) {
        let (db_path, backups_dir) = journal_paths(state).unwrap();
        *state.db.lock().unwrap() = Some(
            crate::db::open_database(&db_path, crate::db::fixture_password(), &backups_dir)
                .unwrap(),
        );
    }

    #[test]
    fn test_open_then_list_then_close_round_trip() {
        let (_dir, state, file_name) = state_with_snapshot("round_trip");
        unlock(&state);

        let opened = open_backup_readonly_inner(
            file_name.clone(),
            Some(crate::db::fixture_password()),
            None,
            &state,
        )
        .unwrap();
        assert_eq!(opened.file_name, file_name);
        assert!(!opened.credential_differs);

        let entries = list_backup_entries_inner(&state).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Inspected");
        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].preview, "body text");

        close_inspection(&state);
        assert_eq!(
            list_backup_entries_inner(&state).unwrap_err(),
            "No backup is open for inspection"
        );
    }

    #[test]
    fn test_a_wrong_password_leaves_nothing_open() {
        // A failed open must not leave the previous inspection dangling either — the close
        // happens first precisely so two snapshots' keys are never live at once.
        let (_dir, state, file_name) = state_with_snapshot("wrong_password");
        unlock(&state);

        open_backup_readonly_inner(
            file_name.clone(),
            Some(crate::db::fixture_password()),
            None,
            &state,
        )
        .unwrap();
        assert!(state.inspection.lock().unwrap().is_some());

        assert!(open_backup_readonly_inner(
            file_name,
            Some("not_the_password".to_string()),
            None,
            &state
        )
        .is_err());
        assert!(
            state.inspection.lock().unwrap().is_none(),
            "a failed open left the previous snapshot open"
        );
    }

    #[test]
    fn test_two_credentials_at_once_are_refused() {
        let (_dir, state, file_name) = state_with_snapshot("two_credentials");
        unlock(&state);

        let err = open_backup_readonly_inner(
            file_name,
            Some(crate::db::fixture_password()),
            Some("C:/keys/journal.key".to_string()),
            &state,
        )
        .unwrap_err();

        assert!(err.contains("not two"), "got: {err}");
    }

    #[test]
    fn test_the_commands_that_read_content_refuse_a_locked_journal() {
        let (_dir, state, file_name) = state_with_snapshot("locked_refused");

        assert_eq!(
            open_backup_readonly_inner(
                file_name.clone(),
                Some(crate::db::fixture_password()),
                None,
                &state
            )
            .unwrap_err(),
            "Journal must be unlocked"
        );
        assert_eq!(
            list_backup_entries_inner(&state).unwrap_err(),
            "Journal must be unlocked"
        );

        // The keyless metadata read is the exception, and deliberately so: it is what the
        // pre-auth panel is built on.
        assert!(check_backup_credentials_inner(file_name.clone(), &state).is_ok());
    }

    #[test]
    fn test_inspection_is_dropped_when_the_journal_locks() {
        // The invariant that matters: no lock path may leave a decrypted snapshot open.
        let (_dir, state, file_name) = state_with_snapshot("lock_drops");
        let backups_dir = state.paths.lock().unwrap().user_backups.clone();

        let db = backup::open_snapshot_file(
            &backups_dir,
            &file_name,
            SnapshotCredential::Password(crate::db::fixture_password()),
        )
        .unwrap();
        *state.inspection.lock().unwrap() = Some(InspectedSnapshot {
            journal_key: state.paths().unwrap().journal_key,
            store: backup::StoreKind::User,
            file_name,
            db,
            staged: None,
        });

        close_inspection(&state);

        assert!(
            state.inspection.lock().unwrap().is_none(),
            "the inspection connection survived the lock path"
        );
    }

    /// A panic while the inspection mutex was held must not block the next inspection.
    #[test]
    fn test_close_inspection_clears_a_poisoned_mutex() {
        let (_dir, state, _, _) = make_state("close_poisoned");
        let result = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = state.inspection.lock().unwrap();
                    panic!("deliberately poisoning this mutex for a test");
                })
                .join()
        });
        assert!(result.is_err());

        close_inspection(&state);

        assert!(
            state.inspection.lock().is_ok(),
            "the poison must be cleared"
        );
    }

    #[test]
    fn test_nothing_is_open_for_inspection_by_default() {
        let (_dir, state, _, _) = make_state("nothing_open");
        assert!(state.inspection.lock().unwrap().is_none());
    }

    #[test]
    fn test_a_snapshot_of_the_current_state_is_not_reported_as_drifted() {
        let (_dir, state, file_name) = state_with_snapshot("no_drift");

        let report = check_backup_credentials_inner(file_name.clone(), &state).unwrap();

        assert!(report.compared);
        assert!(!report.differs_from_live);
        assert_eq!(report.snapshot_slot_types, vec!["password".to_string()]);
    }

    #[test]
    fn test_a_name_outside_the_backups_directory_is_refused() {
        // `delete_backup` grew this guard in Milestone 3; every name-taking command needs it.
        let (_dir, state, _) = state_with_snapshot("traversal");
        unlock(&state);

        assert!(
            check_backup_credentials_inner("backup-../../diary.db".to_owned(), &state).is_err()
        );
        assert!(open_backup_readonly_inner(
            "backup-../../diary.db".to_string(),
            Some(crate::db::fixture_password()),
            None,
            &state
        )
        .is_err());
    }

    #[test]
    fn test_an_empty_password_is_refused_rather_than_falling_back_to_the_device_key() {
        let (_dir, state, _, _) = make_state("empty_password");
        assert!(
            resolve_credential(Some("password".to_string()), None, &state).is_ok(),
            "a password alone is a valid credential"
        );

        // An empty password is a user error worth naming, not a silent fallback to the
        // device key — which would otherwise open a local-only journal's snapshot on an
        // empty prompt.
        assert!(resolve_credential(Some(String::new()), None, &state).is_err());
    }

    // ── Task 4.3: per-entry restore ─────────────────────────────────────────────────────

    #[test]
    fn test_status_flags_a_deleted_entry_as_missing() {
        let (_dir, state, file_name) = state_with_snapshot("status_missing");
        unlock(&state);
        open_backup_readonly_inner(file_name, Some(crate::db::fixture_password()), None, &state)
            .unwrap();
        let entries = list_backup_entries_inner(&state).unwrap();
        let id = entries[0].id;

        crate::db::delete_entry_by_id(state.db.lock().unwrap().as_ref().unwrap(), id).unwrap();

        let diffs = list_backup_entries_with_status_inner(&state).unwrap();
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].status, backup::EntryMatchStatus::Missing);
    }

    #[test]
    fn test_list_status_requires_an_open_inspection() {
        let (_dir, state, _) = state_with_snapshot("status_no_inspection");
        unlock(&state);
        assert_eq!(
            list_backup_entries_with_status_inner(&state).unwrap_err(),
            "No backup is open for inspection"
        );
    }

    #[test]
    fn test_restore_entries_adds_alongside_without_overwriting() {
        let (_dir, state, file_name) = state_with_snapshot("restore_adds");
        unlock(&state);
        open_backup_readonly_inner(file_name, Some(crate::db::fixture_password()), None, &state)
            .unwrap();
        let id = list_backup_entries_inner(&state).unwrap()[0].id;

        // Simulate the loss, and add an unrelated entry on the same date so the restore must
        // add alongside it rather than replace it.
        {
            let db_guard = state.db.lock().unwrap();
            let db = db_guard.as_ref().unwrap();
            crate::db::delete_entry_by_id(db, id).unwrap();
            crate::db::insert_entry(
                db,
                &crate::db::DiaryEntry {
                    id: 0,
                    date: "2024-01-15".to_string(),
                    title: "Kept".to_string(),
                    text: "still here".to_string(),
                    word_count: 2,
                    date_created: "2024-01-15T00:00:00Z".to_string(),
                    date_updated: "2024-01-15T00:00:00Z".to_string(),
                    metadata: None,
                    locked: false,
                },
            )
            .unwrap();
        }

        let summary = restore_entries_from_backup_inner(vec![id], &state).unwrap();
        assert_eq!(summary.added_count, 1);
        assert_eq!(summary.restored_ids, vec![id]);
        assert_eq!(summary.failed_entry_id, None);
        assert_eq!(summary.error, None);

        let on_date = crate::db::get_entries_by_date(
            state.db.lock().unwrap().as_ref().unwrap(),
            "2024-01-15",
        )
        .unwrap();
        assert_eq!(
            on_date.len(),
            2,
            "the existing entry must survive alongside the restored one"
        );
        assert!(on_date.iter().any(|e| e.title == "Inspected"));
        assert!(on_date.iter().any(|e| e.title == "Kept"));
    }

    #[test]
    fn test_restore_entries_rejects_an_empty_selection() {
        let (_dir, state, file_name) = state_with_snapshot("restore_empty");
        unlock(&state);
        open_backup_readonly_inner(file_name, Some(crate::db::fixture_password()), None, &state)
            .unwrap();

        let err = restore_entries_from_backup_inner(vec![], &state).unwrap_err();
        assert!(err.contains("Select at least one"));
    }

    #[test]
    fn test_restore_entries_requires_an_open_inspection() {
        let (_dir, state, _) = state_with_snapshot("restore_no_inspection");
        unlock(&state);
        assert_eq!(
            restore_entries_from_backup_inner(vec![1], &state).unwrap_err(),
            "No backup is open for inspection"
        );
    }

    #[test]
    fn test_restore_entries_requires_an_unlocked_journal() {
        let (_dir, state, file_name) = state_with_snapshot("restore_locked");
        unlock(&state);
        open_backup_readonly_inner(file_name, Some(crate::db::fixture_password()), None, &state)
            .unwrap();

        // Lock the journal without going through the real lock path, so the inspection
        // connection stays open and only `db` reads `None` — the exact state this guard has
        // to catch on its own.
        *state.db.lock().unwrap() = None;

        assert_eq!(
            restore_entries_from_backup_inner(vec![1], &state).unwrap_err(),
            "Journal must be unlocked"
        );
    }

    #[test]
    fn device_credentials_require_a_valid_32_byte_key_for_the_selected_journal() {
        let (_fixture, state, db, user) = make_state("device_credentials");
        let app = &state.app_data_dir;
        std::fs::create_dir_all(app).unwrap();
        crate::config::save_diary_dir(app, db.parent().unwrap()).unwrap();
        let id = crate::config::load_journals(app)[0].id.clone();
        state.select_paths(db, user, Some(id.clone())).unwrap();
        assert!(load_auto_key(&state).is_err());
        for malformed in ["ff", &"11".repeat(33), &"zz".repeat(32)] {
            crate::config::save_journal_auto_key(app, &id, Some(malformed)).unwrap();
            assert!(
                matches!(load_auto_key(&state), Err(e) if e == "This device's key could not be read.")
            );
        }
        crate::config::save_journal_auto_key(app, &id, Some(&"11".repeat(32))).unwrap();
        assert!(matches!(load_auto_key(&state), Ok(key) if key == [0x11; 32]));
    }
}
