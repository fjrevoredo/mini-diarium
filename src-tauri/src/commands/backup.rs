//! The `backup` command group — reading and managing snapshots from the UI.
//!
//! Everything here is a thin wrapper over `mini_diarium_core::backup`; the engine, the
//! policy, and every filesystem call live in the core crate. Two properties shape the
//! surface:
//!
//! 1. **Snapshot metadata needs no key.** The manifest is a plaintext sidecar and
//!    `entries.date` is a plaintext column, so a snapshot can be described without unlocking
//!    anything. That is what makes [`list_backups_unauthenticated`] possible, and it is the
//!    whole point: the moment a user most needs to see their backups is the moment the
//!    journal will not open.
//! 2. **Paths never cross the IPC boundary.** The backups directory lives in `DiaryState`,
//!    and [`reveal_backups_folder`] hands it to the OS from Rust. Nothing here returns a
//!    path to the frontend, matching the Privacy Decision the manifest itself follows. The one
//!    exception is outside this module: `get_backup_places` in `commands/auth/auth_journals.rs`,
//!    which the lock screen does not use.
//!
//! Snapshot *file names* do cross, in both directions — they are the only handle the UI has
//! on a snapshot. They are generated stamps carrying no user-chosen text, and every name
//! coming back in is re-validated by the core store before it is joined onto a directory.

use std::path::{Path, PathBuf};

use log::{info, warn};
use tauri::{AppHandle, Emitter, Manager, Wry};

use super::backup_inspect::require_unlocked;
use super::external_backups::FolderOp;
use super::platform::reveal_in_file_manager;
use super::run_blocking;
use crate::backup::external::{self, CatalogSnapshot, CopyStatus, StagedSnapshot};
use crate::backup::{self, BackupHealth, ExternalStore, SnapshotMeta, SnapshotTrigger, StoreKind};
use crate::commands::auth::DiaryState;
use crate::db::DatabaseConnection;

/// Everything the pre-auth view needs, in one round trip.
///
/// Bundled rather than split because the unlock screen has no journal open to re-query and
/// no reason to make two calls for two halves of the same directory read.
#[derive(Debug, serde::Serialize)]
pub struct BackupOverview {
    journal_id: Option<String>,
    journal_key: String,
    enabled: bool,
    pub(super) user: StoreOverview,
    safety: StoreOverview,
}
#[derive(Debug, serde::Deserialize)]
pub struct BackupRef {
    pub journal_key: String,
    pub store: StoreKind,
    pub file_name: String,
}
#[cfg(test)]
impl From<String> for BackupRef {
    fn from(file_name: String) -> Self {
        Self {
            journal_key: "unregistered".into(),
            store: StoreKind::User,
            file_name,
        }
    }
}
/// A backup from a selected folder, copied to this device before any journal lock was taken.
pub(super) struct ExternalRead {
    pub store: ExternalStore,
    pub staged: StagedSnapshot,
    pub op: FolderOp,
}

/// Keep the selected journal stable through the last use of the snapshot.
pub(super) struct LockedStore<'a> {
    _ops: std::sync::MutexGuard<'a, ()>,
    pub paths: super::auth::JournalPaths,
    store: StoreKind,
    pub external: Option<ExternalRead>,
}

impl<'a> LockedStore<'a> {
    fn acquire(state: &'a DiaryState, journal_key: &str, store: StoreKind) -> Result<Self, String> {
        let ops = state
            .backup_ops
            .lock()
            .map_err(|_| "Journal state lock failed")?;
        let paths = state.paths()?;
        if paths.journal_key != journal_key {
            return Err("Journal selection changed".into());
        }
        state.ensure_journal_selected(&paths.db_path)?;
        Ok(Self {
            _ops: ops,
            paths,
            store,
            external: None,
        })
    }

    /// The local folder with the snapshot. Never a folder on a selected drive.
    pub fn dir(&self) -> &Path {
        if let Some(read) = &self.external {
            return read.staged.dir();
        }
        match self.store {
            StoreKind::User => &self.paths.user_backups,
            StoreKind::Safety => &self.paths.safety_backups,
        }
    }

    fn verify(&self, db: &DatabaseConnection, file_name: &str) -> Result<SnapshotMeta, String> {
        match &self.external {
            Some(read) => external::verify_staged(db, &read.store, &read.staged, read.op.io()),
            None => backup::verify_snapshot_file(db, self.dir(), file_name),
        }
    }

    /// Deletes one snapshot. For a selected folder it releases the journal locks first,
    /// because the folder can be slow.
    fn delete(self, state: &DiaryState, file_name: String) -> Result<(), String> {
        let folder = match self.store {
            StoreKind::User => self.paths.external.clone(),
            StoreKind::Safety => None,
        };
        let Some(folder) = folder else {
            close_matching(state, self.store, Some(&file_name))?;
            return backup::delete_snapshot(self.dir(), &file_name);
        };
        let op = state.external.begin(folder.journal_id())?;
        close_matching(state, StoreKind::User, Some(&file_name))?;
        drop(self);
        op.run(move |io| external::delete_external(&folder, &file_name, io))
    }
}

pub(super) fn open_session(state: &DiaryState) -> Result<Option<u64>, String> {
    let db = state.db.lock().map_err(|_| "Journal state lock failed")?;
    Ok(db.as_ref().map(|db| db.session_id()))
}

impl BackupRef {
    pub(super) fn resolve_unlocked<'a>(
        &self,
        state: &'a DiaryState,
    ) -> Result<LockedStore<'a>, String> {
        // Before the slow copy, and again below: the journal can lock during the copy.
        require_unlocked(state)?;
        let store = self.resolve(state)?;
        require_unlocked(state)?;
        Ok(store)
    }

    /// Finds the snapshot and keeps the journal selection stable. Call it without locks: a
    /// snapshot in a selected folder is copied to this device first, which can be slow.
    pub(super) fn resolve<'a>(&self, state: &'a DiaryState) -> Result<LockedStore<'a>, String> {
        let session = open_session(state)?;
        let read = match self.external_store(state)? {
            Some(store) => {
                let op = state.external.begin(store.journal_id())?;
                let (from, name) = (store.clone(), self.file_name.clone());
                let staged = op.run(move |io| external::stage_for_read(&from, &name, io))?;
                Some(ExternalRead { store, staged, op })
            }
            None => None,
        };

        let mut store = self.resolve_in_place(state)?;
        let external = read.as_ref().map(|r| &r.store);
        if self.store == StoreKind::User && store.paths.external.as_ref() != external {
            return Err("Journal selection changed".into());
        }
        if let Some(read) = &read {
            read.op.ensure_active()?;
            // The copy ran without locks, so its result belongs only to the session that
            // asked for it. `backup_ops` is held now, and every lock path needs it.
            match open_session(state)? {
                now if now == session => {}
                None => return Err("Journal must be unlocked".into()),
                Some(_) => return Err("Journal selection changed".into()),
            }
        }
        store.external = read;
        Ok(store)
    }

    /// Like [`Self::resolve`] without the copy, for a caller that does not read the file.
    fn resolve_in_place<'a>(&self, state: &'a DiaryState) -> Result<LockedStore<'a>, String> {
        let store = LockedStore::acquire(state, &self.journal_key, self.store)?;
        if !backup::is_snapshot_file_name(&self.file_name) {
            return Err("Invalid backup file name".into());
        }
        Ok(store)
    }

    /// The selected folder that holds this snapshot, or `None` for a local store.
    fn external_store(&self, state: &DiaryState) -> Result<Option<ExternalStore>, String> {
        let store = self.resolve_in_place(state)?;
        Ok(match self.store {
            StoreKind::User => store.paths.external.clone(),
            StoreKind::Safety => None,
        })
    }
}

/// The state of a selected backup folder. Never the folder itself: the lock screen gets this.
#[derive(Debug, serde::Serialize)]
pub struct ExternalState {
    #[serde(flatten)]
    overview: external::ExternalOverview,
    copying: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct StoreOverview {
    error: bool,
    /// Present when the user selected the folder of this store.
    pub external: Option<ExternalState>,
    pub snapshots: Vec<CatalogSnapshot>,
    pub health: BackupHealth,
}

fn local_snapshots(dir: &Path) -> Result<Vec<CatalogSnapshot>, String> {
    let snapshots = backup::list_snapshots(dir)?.into_iter();
    Ok(snapshots
        .map(|meta| CatalogSnapshot {
            meta,
            pending: false,
            damaged: false,
        })
        .collect())
}

/// Reads local data only, so it answers at once when the folder does not.
fn external_overview(state: &DiaryState, store: &ExternalStore, db_path: &Path) -> StoreOverview {
    let (copying, stalled) = state.external.worker_state(store.journal_id());
    let mut overview = external::catalog_overview(store);
    if stalled {
        overview.status = Some(CopyStatus::Unavailable);
    }
    StoreOverview {
        error: false,
        external: Some(ExternalState {
            overview,
            copying: copying && !stalled,
        }),
        snapshots: external::list_catalog(store),
        health: external::catalog_health(store, db_path),
    }
}

/// Lists the active journal's snapshots, newest first.
#[tauri::command]
pub async fn list_backups(app: AppHandle) -> Result<Vec<CatalogSnapshot>, String> {
    super::run_editor_command(app, list_backups_inner).await
}

pub(crate) fn list_backups_inner(state: &DiaryState) -> Result<Vec<CatalogSnapshot>, String> {
    let paths = state.paths()?;
    match &paths.external {
        Some(store) => Ok(external::list_catalog(store)),
        None => local_snapshots(&paths.user_backups),
    }
}

/// Aggregate state of the active journal's user backups.
#[tauri::command]
pub async fn get_backup_health(app: AppHandle) -> Result<BackupHealth, String> {
    super::run_editor_command(app, get_backup_health_inner).await
}

pub(crate) fn get_backup_health_inner(state: &DiaryState) -> Result<BackupHealth, String> {
    let paths = state.paths()?;
    Ok(user_backup_health(state, &paths))
}

/// The state of the user backups, with a failure that the backups folder could not record.
pub(super) fn user_backup_health(
    state: &DiaryState,
    paths: &super::auth::JournalPaths,
) -> BackupHealth {
    match &paths.external {
        Some(store) => external::catalog_health(store, &paths.db_path),
        None => backup::backup_health(&paths.user_backups, &paths.db_path).with_recorded_failure(
            paths
                .failure_record(&state.app_data_dir)
                .and_then(|record| record.latest()),
        ),
    }
}

/// The pre-auth read: snapshots plus health, with no database opened and no key involved.
///
/// Deliberately a separate command from [`list_backups`] rather than a flag on it. The
/// difference is not the payload — it is the promise, and a caller reaching for this name is
/// asserting that it must work against a journal that cannot be unlocked. `db_path` is only
/// ever `stat`ed here, never opened.
#[tauri::command]
pub async fn list_backups_unauthenticated(app: AppHandle) -> Result<BackupOverview, String> {
    super::run_editor_command(app, backup_overview).await
}

pub(super) fn backup_overview(state: &DiaryState) -> Result<BackupOverview, String> {
    let _ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    let paths = state.paths()?;
    state.ensure_journal_selected(&paths.db_path)?;
    let read = |dir: &Path, health: BackupHealth| {
        let snapshots = local_snapshots(dir);
        StoreOverview {
            error: snapshots.is_err() || !health.directory_accessible,
            external: None,
            snapshots: snapshots.unwrap_or_default(),
            health,
        }
    };
    Ok(BackupOverview {
        enabled: crate::config::user_backups_enabled(
            &state.app_data_dir,
            paths.journal_id.as_deref(),
        ),
        user: match &paths.external {
            Some(store) => external_overview(state, store, &paths.db_path),
            None => read(&paths.user_backups, user_backup_health(state, &paths)),
        },
        safety: read(
            &paths.safety_backups,
            backup::store_health(&paths.safety_backups, &paths.db_path, StoreKind::Safety),
        ),
        journal_id: paths.journal_id,
        journal_key: paths.journal_key,
    })
}

/// Compares the list with the selected folder and copies what waits. Works while the journal is
/// locked, because the files are encrypted. Read the overview again afterwards.
#[tauri::command]
pub async fn refresh_user_backups(app: AppHandle) -> Result<(), String> {
    run_blocking(app, |app| {
        let state = app.state::<DiaryState>();
        if let Some(store) = state.paths()?.external {
            state.external.kick(store.journal_id());
            state.external.wait(store.journal_id());
        }
        Ok(())
    })
    .await
}

pub(super) fn require_journal(
    state: &DiaryState,
    id: &str,
) -> Result<super::auth::JournalPaths, String> {
    let paths = state.paths()?;
    if paths.journal_id.as_deref() != Some(id)
        || state
            .db
            .lock()
            .map_err(|_| "Journal state lock failed")?
            .is_none()
    {
        return Err("Journal must be unlocked".into());
    }
    Ok(paths)
}

#[tauri::command]
pub async fn set_user_backups_enabled(
    journal_id: String,
    enabled: bool,
    app: AppHandle,
) -> Result<(), String> {
    super::run_editor_command(app, move |state| {
        let _ops = state
            .backup_ops
            .lock()
            .map_err(|_| "Journal state lock failed")?;
        require_journal(state, &journal_id)?;
        crate::config::set_user_backups_enabled(&state.app_data_dir, &journal_id, enabled)
    })
    .await
}

#[tauri::command]
pub async fn delete_user_backups(
    journal_id: String,
    app: AppHandle,
) -> Result<external::ExternalDeleteSummary, String> {
    run_blocking(app, move |app| {
        delete_user_backups_inner(&journal_id, &app.state::<DiaryState>())
    })
    .await
}

pub(crate) fn delete_user_backups_inner(
    journal_id: &str,
    state: &DiaryState,
) -> Result<external::ExternalDeleteSummary, String> {
    let ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    let paths = require_journal(state, journal_id)?;
    if crate::config::user_backups_enabled(&state.app_data_dir, Some(journal_id)) {
        return Err("Automatic backups are enabled".into());
    }
    let Some(store) = paths.external else {
        close_matching(state, StoreKind::User, None)?;
        let summary = backup::clear_snapshots(&paths.user_backups)?;
        // The manifest and its failure record go away with the last snapshot, so this one does too.
        // When files stay, the folder still has the problem.
        if summary.failed == 0 {
            if let Some(record) = paths.failure_record(&state.app_data_dir) {
                record.clear();
            }
        }
        return Ok(external::ExternalDeleteSummary {
            deleted: summary.deleted,
            failed: summary.failed,
            folder_unavailable: false,
        });
    };
    let op = state.external.begin(journal_id)?;
    close_matching(state, StoreKind::User, None)?;
    drop(ops);
    op.run(move |io| external::clear_external(&store, io))
}

pub(super) fn close_matching(
    state: &DiaryState,
    store: StoreKind,
    name: Option<&str>,
) -> Result<(), String> {
    let mut guard = state
        .inspection
        .lock()
        .map_err(|_| "Inspection lock failed")?;
    if guard
        .as_ref()
        .is_some_and(|s| s.store == store && name.is_none_or(|n| n == s.file_name))
    {
        guard.take();
    }
    Ok(())
}

/// Takes a snapshot the user explicitly asked for.
///
/// `Manual` bypasses the deduplication and minimum-interval rules, so pressing the button
/// always produces a snapshot. Anything else would be a button that silently does nothing.
///
/// With a selected folder it waits for the copy. The result says whether the snapshot still
/// waits for the folder.
#[tauri::command]
pub async fn create_backup_now(app: AppHandle) -> Result<ManualBackup, String> {
    run_blocking(app, |app| {
        create_backup_and_copy(&app.state::<DiaryState>())
    })
    .await
}

#[derive(Debug, serde::Serialize)]
pub struct ManualBackup {
    pub snapshot: SnapshotMeta,
    /// The snapshot is safe on this device, but not in the selected folder yet.
    pub pending: bool,
}

pub(crate) fn create_backup_and_copy(state: &DiaryState) -> Result<ManualBackup, String> {
    let (snapshot, store) = create_locally(state)?;
    let mut pending = false;
    if let Some(store) = store {
        state.external.kick(store.journal_id());
        state.external.wait(store.journal_id());
        // A copy keeps its name, unless the folder has another file with it. Then the waiting
        // record is gone as well.
        pending = external::list_catalog(&store)
            .iter()
            .any(|s| s.pending && s.meta.file_name == snapshot.file_name);
    }
    Ok(ManualBackup { snapshot, pending })
}

/// The testable core of [`create_backup_now`]. See `restore_backup_inner`'s doc comment for
/// why these commands split a `State`-free inner function out.
#[cfg(test)]
pub(crate) fn create_backup_now_inner(state: &DiaryState) -> Result<SnapshotMeta, String> {
    Ok(create_locally(state)?.0)
}

/// Takes the snapshot under the journal locks. Returns the store that it must be copied to.
fn create_locally(state: &DiaryState) -> Result<(SnapshotMeta, Option<ExternalStore>), String> {
    let _backup_ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;

    let paths = state.paths()?;

    let db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let db = db_state.as_ref().ok_or("Journal must be unlocked")?;

    let enabled =
        crate::config::user_backups_enabled(&state.app_data_dir, paths.journal_id.as_deref());
    let outcome = super::backup_triggers::take_user_snapshot(
        db,
        &paths.user_target(&state.app_data_dir),
        enabled,
        SnapshotTrigger::Manual,
    )?;
    let snapshot = outcome
        .created()
        .cloned()
        .ok_or("Snapshot was skipped unexpectedly")?;
    Ok((snapshot, paths.external))
}

/// Re-checks one snapshot against the live master key and records the result.
///
/// Returns the updated record rather than a bare boolean so the UI refreshes the row it just
/// acted on without re-listing the whole directory.
#[tauri::command]
pub async fn verify_backup(reference: BackupRef, app: AppHandle) -> Result<SnapshotMeta, String> {
    run_blocking(app, |app| {
        verify_backup_inner(reference, &app.state::<DiaryState>())
    })
    .await
}

/// The testable core of [`verify_backup`]. See `restore_backup_inner`'s doc comment for why
/// these commands split a `State`-free inner function out.
pub(crate) fn verify_backup_inner(
    reference: impl Into<BackupRef>,
    state: &DiaryState,
) -> Result<SnapshotMeta, String> {
    let reference = reference.into();
    let store = reference.resolve_unlocked(state)?;
    let file_name = reference.file_name;

    let db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let db = db_state.as_ref().ok_or("Journal must be unlocked")?;

    store.verify(db, &file_name)
}

/// Deletes one snapshot.
///
/// Requires an unlocked journal — not because deletion needs a key, but because destroying a
/// backup should not be reachable from the screen shown to whoever finds the machine locked.
#[tauri::command]
pub async fn delete_backup(reference: BackupRef, app: AppHandle) -> Result<(), String> {
    run_blocking(app, |app| {
        delete_backup_inner(reference, &app.state::<DiaryState>())
    })
    .await
}

/// The testable core of [`delete_backup`]. See `restore_backup_inner`'s doc comment for why
/// these commands split a `State`-free inner function out.
pub(crate) fn delete_backup_inner(
    reference: impl Into<BackupRef>,
    state: &DiaryState,
) -> Result<(), String> {
    let reference = reference.into();
    let store = reference.resolve_in_place(state)?;
    require_unlocked(state)?;
    store.delete(state, reference.file_name)?;
    info!("Snapshot deleted by the user");
    Ok(())
}

/// Opens the active journal's backups directory in the OS file manager.
///
/// The path is resolved and handed over entirely in Rust. The frontend equivalent would
/// require sending the path to the WebView first, which the Privacy Decision avoids
/// everywhere else in this subsystem.
///
/// `opener:default` already grants `allow-reveal-item-in-dir`, so this needs no capability
/// change.
#[tauri::command]
pub async fn reveal_backups_folder(
    store: StoreKind,
    journal_key: String,
    app: AppHandle,
) -> Result<(), String> {
    run_blocking(app, move |app| {
        reveal_store(store, &journal_key, &app.state::<DiaryState>(), |target| {
            reveal_in_file_manager(target)
                .map_err(|e| format!("Failed to open the backups folder: {e}"))
        })
    })
    .await
}

pub(super) fn reveal_store(
    kind: StoreKind,
    journal_key: &str,
    state: &DiaryState,
    reveal: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let store = LockedStore::acquire(state, journal_key, kind)?;
    if let (StoreKind::User, Some(folder)) = (kind, store.paths.external.clone()) {
        let op = state.external.begin(folder.journal_id())?;
        drop(store);
        return op.run(move |io| reveal(&external_reveal_target(&folder, io)?));
    }
    let target = reveal_target(store.dir())?;
    drop(store);
    reveal(&target)
}

/// Like [`reveal_target`] for a selected folder: the list comes from the local catalog, so no
/// backup is opened there.
fn external_reveal_target(
    store: &ExternalStore,
    io: &dyn external::StoreIo,
) -> Result<PathBuf, String> {
    if !external::store_answers(store, io) {
        return Err(CopyStatus::Unavailable.message().into());
    }
    let dir = store.dir();
    let newest = external::catalog_reveal_name(store)
        .map(|name| dir.join(name))
        .filter(|path| path.is_file());
    Ok(newest.unwrap_or_else(|| dir.join(backup::MANIFEST_FILE)))
}

/// Picks the item [`reveal_backups_folder`] selects, which is always a file **inside**
/// `backups_dir`: the newest snapshot, else the manifest.
///
/// [`reveal_in_file_manager`] opens the *parent* of what it is given. Revealing `backups_dir`
/// itself would open `backups/`, and when several journals share one folder that directory
/// also holds the other journals' `backups/{name}` folders (TODO-0113). So this never falls
/// back to the directory. With nothing inside to select, it returns an error. Both error
/// strings are matched verbatim by `mapTauriError` (`errors.noBackupsYet`), so keep them in
/// sync with `src/lib/errors.ts`.
fn reveal_target(backups_dir: &Path) -> Result<PathBuf, String> {
    if !backups_dir.is_dir() {
        return Err("The backups folder does not exist yet".to_string());
    }

    let newest = backup::list_snapshots(backups_dir)
        .ok()
        .and_then(|s| s.first().map(|meta| backups_dir.join(&meta.file_name)))
        .filter(|path| path.is_file());
    if let Some(path) = newest {
        return Ok(path);
    }

    let manifest = backups_dir.join(backup::MANIFEST_FILE);
    if manifest.is_file() {
        return Ok(manifest);
    }

    Err("There are no backups to show yet".to_string())
}

/// What a completed restore attempt looked like, for the confirmation the frontend shows.
#[derive(Debug, serde::Serialize)]
pub struct RestoreSummary {
    /// `true` only when the journal now holds the restored snapshot's content.
    pub restored: bool,
    /// The safety snapshot taken before the restore began — present unless the attempt was
    /// aborted before that point (an unreadable, too-old, or undecryptable target).
    pub safety_store: StoreKind,
    pub safety_snapshot: Option<String>,
    /// The safety snapshot's `created_at` timestamp, alongside its filename.
    ///
    /// The frontend's success message needs to *name* the safety snapshot without depending
    /// on a subsequent `list_backups` refresh succeeding — that refresh can fail (or simply
    /// not have run yet) even though the restore itself, and the safety snapshot it took,
    /// already committed. Carrying the timestamp here makes that message immutable: it comes
    /// straight from the restore outcome, not a re-query of the directory.
    pub safety_snapshot_created_at: Option<String>,
}

/// Rolls the live journal back to one snapshot.
///
/// Takes a `PreRestore` safety snapshot of the current state first, aborting if that fails,
/// then performs an atomic file swap — the same write-then-rename primitive that takes a
/// snapshot, aimed the other direction — and reopens the journal, migrating it if the restored
/// snapshot predates the current schema. No credential is asked for: `change_password`
/// re-wraps the master key rather than re-encrypting entries, so the key already held by the
/// live connection is the key every snapshot this journal ever produced was encrypted with.
///
/// On a failure discovered *after* the file swap has begun, the journal is automatically
/// rolled back to the safety snapshot and the error says so.
///
/// `async`: a backup in a selected folder is copied to this device first, and a restore of a
/// large journal must not block the WebView event thread either.
#[tauri::command]
pub async fn restore_backup(
    reference: BackupRef,
    app: AppHandle<Wry>,
) -> Result<RestoreSummary, String> {
    run_blocking(app, |app| restore_and_report(reference, app)).await
}

fn restore_and_report(
    reference: BackupRef,
    app: &AppHandle<Wry>,
) -> Result<RestoreSummary, String> {
    let state = app.state::<DiaryState>();
    let _no_jobs = state.jobs.close();
    let was_open = state.db.lock().is_ok_and(|db| db.is_some());
    let result = restore_backup_inner(reference, &state);

    // The one case restore cannot paper over: neither the restored file nor the safety
    // snapshot could be reopened, and `state.db` is `None` now. The frontend must be told —
    // otherwise it keeps showing the unlocked app shell over a journal that is actually
    // locked, and the next entry read fails with a confusing error instead of this one.
    let now_locked = was_open && state.db.lock().is_ok_and(|db| db.is_none());
    if now_locked {
        if let Err(e) = app.emit(
            "journal-locked",
            RestoreLockedEventPayload {
                reason: "restore-failed".to_string(),
            },
        ) {
            warn!("Failed to emit journal-locked event after a failed restore: {e}");
        }
    }

    result
}

/// The testable core of [`restore_backup`]. Split out so the whole restore sequence can be
/// unit-tested without an `AppHandle` — see "testable command cores" in
/// `docs/best-practices/TAURI_BEST_PRACTICES.md`. Does not emit events; the Tauri command
/// wrapper handles that after this returns.
///
/// Acquires `state.backup_ops` before `state.db`, the same order the other three
/// backups-directory-mutating commands (`create_backup_now_inner`, `verify_backup_inner`,
/// `delete_backup_inner`) use, so none of the four can run concurrently against each other.
pub(crate) fn restore_backup_inner(
    reference: impl Into<BackupRef>,
    state: &DiaryState,
) -> Result<RestoreSummary, String> {
    let reference = reference.into();
    let _no_jobs = state.jobs.close();
    let store = reference.resolve_unlocked(state)?;
    let safety = backup::SafetyBackupsDir::from_path(store.paths.safety_backups.clone());
    let file_name = reference.file_name;
    // A restore is about to replace the very file a decrypted inspection connection might be
    // reading from. Tear it down first, exactly as every lock path already does.
    crate::commands::backup_inspect::close_inspection(state);

    // The guard is held for the whole operation rather than released and reacquired around
    // it. Dropping it mid-operation would leave `state.db` reading `None` for as long as the
    // restore takes: a concurrent auto-lock check would see "already locked" and silently
    // no-op, and this call would then reinstall a connection into a journal an auto-lock path
    // had just decided should stay locked.
    let mut db_guard = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let db = db_guard.take().ok_or("Journal must be unlocked")?;

    let ctx = backup::BackupContext::safety(
        &store.paths.db_path,
        &safety,
        Some(env!("CARGO_PKG_VERSION")),
        &[],
    );
    let outcome = backup::restore_from_snapshot(db, &ctx, store.dir(), &file_name);
    *db_guard = outcome.db;
    drop(db_guard);

    match outcome.error {
        None => {
            info!("Journal restored from a backup");
            // `to_rfc3339_opts(AutoSi, true)` matches the "Z"-suffixed format `SnapshotMeta`
            // itself serializes to elsewhere (chrono's serde impl), not `to_rfc3339()`'s
            // "+00:00" — both parse fine on the frontend, but staying consistent avoids two
            // different-looking timestamp formats for the same underlying value.
            let safety_snapshot_created_at = outcome.safety_snapshot.as_ref().map(|s| {
                s.created_at
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
            });
            Ok(RestoreSummary {
                restored: outcome.restored,
                safety_store: StoreKind::Safety,
                safety_snapshot: outcome.safety_snapshot.map(|s| s.file_name),
                safety_snapshot_created_at,
            })
        }
        Some(err) => Err(err),
    }
}

/// Mirrors `auth::JournalLockedEventPayload`'s wire shape. That type stays private to `auth`
/// (it owns the user-facing lock flow); this is the one other place that needs to emit the
/// same event, for the unrecoverable-restore case above.
#[derive(Clone, serde::Serialize)]
struct RestoreLockedEventPayload {
    reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::auth::test_helpers::make_state;
    use crate::db::{create_database, insert_entry, DiaryEntry};

    fn journal_paths(state: &DiaryState) -> Result<(PathBuf, PathBuf), String> {
        let paths = state.paths()?;
        Ok((paths.db_path, paths.user_backups))
    }

    #[test]
    fn locked_overview_isolates_a_blocked_user_folder() {
        let (_fixture, state, _, user) = make_state("overview");
        std::fs::create_dir_all(state.paths().unwrap().safety_backups).unwrap();
        std::fs::write(user, b"blocked").unwrap();
        let overview = backup_overview(&state).unwrap();
        assert!(overview.user.error);
        assert!(!overview.safety.error);
        assert!(overview.safety.snapshots.is_empty());
    }

    #[test]
    fn references_bind_both_store_and_journal() {
        let (_fixture, state, db, user) = make_state("references");
        let mut reference = BackupRef::from("backup-2026-01-01-00h00m00.db".to_owned());
        assert_eq!(reference.resolve(&state).unwrap().dir(), user);
        reference.store = StoreKind::Safety;
        assert_eq!(
            reference.resolve(&state).unwrap().dir(),
            state.paths().unwrap().safety_backups
        );
        reference.file_name = "backup-../../file.db".into();
        assert!(reference.resolve(&state).is_err());
        state.select_paths(db, user, Some("next".into())).unwrap();
        assert_eq!(
            reference.resolve(&state).err().unwrap(),
            "Journal selection changed"
        );
    }

    #[test]
    fn disabled_automatic_backups_leave_manual_and_safety_copies_available() {
        use crate::commands::backup_triggers::{
            snapshot_after_unlock, snapshot_before_destructive, take_connection_and_snapshot,
        };
        let (_fixture, state, db, user) = make_state("disabled");
        state
            .select_paths(db.clone(), user.clone(), Some("test".into()))
            .unwrap();
        let journal = crate::config::JournalConfig {
            id: "test".into(),
            path: db.parent().unwrap().display().to_string(),
            name: "Test".into(),
            db_filename: None,
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: Some(false),
            auto_key: None,
            require_all_auth: None,
        };
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        crate::config::save_journals(&state.app_data_dir, &[journal], "test").unwrap();
        *state.db.lock().unwrap() = Some(create_database(&db, "pw".into()).unwrap());
        snapshot_after_unlock(&state);
        assert!(backup::list_snapshots(&user).unwrap().is_empty());
        assert!(require_journal(&state, "other").is_err());
        assert_eq!(require_journal(&state, "test").unwrap().user_backups, user);
        let manual = create_backup_now_inner(&state).unwrap();
        let manifest = user.join(backup::MANIFEST_FILE);
        let original = std::fs::read(&manifest).unwrap();
        snapshot_before_destructive(&state, "reset");
        let safety = state.paths().unwrap().safety_backups;
        assert_eq!(backup::list_snapshots(&safety).unwrap().len(), 1);
        let source = BackupRef {
            journal_key: "test".into(),
            store: StoreKind::User,
            file_name: manual.file_name,
        };
        restore_backup_inner(source, &state).unwrap();
        assert_eq!(backup::list_snapshots(&safety).unwrap().len(), 2);
        take_connection_and_snapshot(&state, SnapshotTrigger::Lock)
            .unwrap()
            .recv()
            .unwrap();
        assert!(state.db.lock().unwrap().is_none());
        assert_eq!(std::fs::read(manifest).unwrap(), original);
    }

    fn entry(title: &str) -> DiaryEntry {
        DiaryEntry {
            id: 0,
            date: "2024-01-15".to_string(),
            title: title.to_string(),
            text: "body".to_string(),
            word_count: 1,
            date_created: "2024-01-15T00:00:00Z".to_string(),
            date_updated: "2024-01-15T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        }
    }

    /// The command bodies minus `State`, which cannot be constructed outside a Tauri app.
    /// Each of these is the whole of its command apart from the state extraction.
    fn seeded(
        name: &str,
    ) -> (
        crate::commands::auth::test_helpers::TestFixture,
        crate::commands::auth::DiaryState,
    ) {
        let (fixture, state, db_path, _backups) = make_state(name);
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        *state.db.lock().unwrap() = Some(db);
        (fixture, state)
    }

    #[test]
    fn test_journal_paths_are_readable_while_the_journal_is_locked() {
        // The pre-auth view depends on this: `db_path` and `backups_dir` must survive the
        // journal being locked, or the unlock screen has nothing to read.
        let (_fixture, state, db_path, backups_dir) = make_state("backup_cmd_locked_paths");
        assert!(state.db.lock().unwrap().is_none());

        let (read_db, read_backups) = journal_paths(&state).unwrap();
        assert_eq!(read_db, db_path);
        assert_eq!(read_backups, backups_dir);
    }

    #[test]
    fn test_unauthenticated_overview_describes_snapshots_without_a_key() {
        let (_fixture, state) = seeded("backup_cmd_unauth");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        {
            let db_state = state.db.lock().unwrap();
            let ctx = backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.6.6"));
            backup::create_snapshot(db_state.as_ref().unwrap(), &ctx, SnapshotTrigger::Manual)
                .unwrap();
        }

        // Lock the journal, then read as the unlock screen would.
        *state.db.lock().unwrap() = None;

        let snapshots = backup::list_snapshots(&backups_dir).unwrap();
        let health = backup::backup_health(&backups_dir, &db_path);

        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].entry_count, Some(1));
        assert_eq!(snapshots[0].auth_slot_types, vec!["password".to_string()]);
        assert_eq!(health.snapshot_count, 1);
        assert!(health.directory_accessible);
    }

    #[test]
    fn test_the_unauthenticated_payload_carries_no_user_content() {
        // The pre-auth payload must pass the same privacy gate as the manifest itself.
        let (_fixture, state) = seeded("backup_cmd_privacy");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        {
            let db_state = state.db.lock().unwrap();
            let db = db_state.as_ref().unwrap();
            insert_entry(db, &entry("A very memorable entry title")).unwrap();
            crate::db::create_tag(db, "confidential-tag-name").unwrap();
            let ctx = backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.6.6"));
            backup::create_snapshot(db, &ctx, SnapshotTrigger::Manual).unwrap();
        }

        let overview = StoreOverview {
            error: false,
            external: None,
            snapshots: local_snapshots(&backups_dir).unwrap(),
            health: backup::backup_health(&backups_dir, &db_path),
        };
        let json = serde_json::to_string(&overview).unwrap();

        for secret in [
            "A very memorable entry title",
            "confidential-tag-name",
            "body",
        ] {
            assert!(
                !json.contains(secret),
                "the pre-auth payload leaked {secret:?}"
            );
        }
        // And no filesystem path — `file_name` is a bare stamp, never a directory.
        assert!(!json.contains(backups_dir.to_str().unwrap()));
    }

    #[test]
    fn test_delete_rejects_a_name_the_engine_does_not_own() {
        let (_fixture, state) = seeded("backup_cmd_delete_guard");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        assert!(backup::delete_snapshot(&backups_dir, "backup-../../diary.db").is_err());
        assert!(backup::delete_snapshot(&backups_dir, "manifest.json").is_err());
        assert!(db_path.exists(), "the live journal was reachable by name");
    }

    // ── Task 4.2: restore_backup ───────────────────────────────────────────────────────

    #[test]
    fn test_restore_replaces_the_journal_and_leaves_it_unlocked() {
        let (_fixture, state) = seeded("backup_cmd_restore_happy");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        let target = {
            let db_state = state.db.lock().unwrap();
            let db = db_state.as_ref().unwrap();
            let ctx = backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.6.6"));
            backup::create_snapshot(db, &ctx, SnapshotTrigger::Manual)
                .unwrap()
                .created()
                .unwrap()
                .file_name
                .clone()
        };
        insert_entry(
            state.db.lock().unwrap().as_ref().unwrap(),
            &entry("Written after the snapshot"),
        )
        .unwrap();

        let summary = restore_backup_inner(target.clone(), &state).unwrap();

        assert!(summary.restored);
        assert_eq!(summary.safety_snapshot.as_deref().map(|_| ()), Some(()));
        assert!(
            state.db.lock().unwrap().is_some(),
            "a successful restore must leave the journal unlocked"
        );
        assert_eq!(
            crate::db::get_all_entries(state.db.lock().unwrap().as_ref().unwrap())
                .unwrap()
                .len(),
            1,
            "the entry written after the snapshot must not survive the restore"
        );
    }

    #[test]
    fn test_restore_summary_names_the_safety_snapshots_timestamp() {
        // Task A4: the frontend must be able to name the safety snapshot in the success
        // message without depending on a subsequent list_backups refresh succeeding.
        let (_fixture, state) = seeded("backup_cmd_restore_safety_timestamp");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        let target = {
            let db_state = state.db.lock().unwrap();
            let db = db_state.as_ref().unwrap();
            let ctx = backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.6.6"));
            backup::create_snapshot(db, &ctx, SnapshotTrigger::Manual)
                .unwrap()
                .created()
                .unwrap()
                .file_name
                .clone()
        };

        let summary = restore_backup_inner(target, &state).unwrap();

        let safety_file_name = summary
            .safety_snapshot
            .clone()
            .expect("a successful restore always takes a safety snapshot");
        let safety_created_at = summary
            .safety_snapshot_created_at
            .clone()
            .expect("the safety snapshot's timestamp must be returned alongside its name");

        let listed = backup::list_snapshots(&state.paths().unwrap().safety_backups).unwrap();
        let actual = listed
            .iter()
            .find(|s| s.file_name == safety_file_name)
            .expect("the safety snapshot named in the summary must actually exist on disk");
        assert_eq!(
            safety_created_at,
            actual
                .created_at
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
            "safety_snapshot_created_at must match the safety snapshot's actual created_at"
        );
    }

    #[test]
    fn test_restore_refuses_a_locked_journal() {
        let (_fixture, state, _db_path, _backups_dir) = make_state("backup_cmd_restore_locked");
        assert_eq!(
            restore_backup_inner("backup-2026-01-01-00h00m00.db".to_string(), &state).unwrap_err(),
            "Journal must be unlocked"
        );
    }

    #[test]
    fn test_restore_of_an_unknown_snapshot_leaves_the_journal_untouched_and_unlocked() {
        let (_fixture, state) = seeded("backup_cmd_restore_missing");

        let err = restore_backup_inner("backup-does-not-exist.db".to_string(), &state)
            .expect_err("a missing snapshot must be refused");
        assert!(!err.is_empty());

        assert!(
            state.db.lock().unwrap().is_some(),
            "an aborted restore must not leave the journal locked"
        );
    }

    // ── Task A2: the four IPC-reachable backup commands serialize on `backup_ops` ──────
    //
    // `assert_serializes_on_backup_ops` lives in `auth::test_helpers` — shared with
    // `backup_triggers`'s own Task F3 tests, which prove the trigger paths serialize against
    // this same lock.

    use crate::commands::auth::test_helpers::assert_serializes_on_backup_ops;

    #[test]
    fn test_backup_ops_serializes_delete_backup_against_a_concurrent_holder() {
        let (_fixture, state) = seeded("backup_cmd_ops_lock_delete");
        assert_serializes_on_backup_ops(&state, || {
            // The target need not exist — `delete_backup_inner` still has to wait for
            // `backup_ops` before it can even read the directory to look for it.
            let _ = delete_backup_inner("backup-does-not-exist.db".to_string(), &state);
        });
    }

    #[test]
    fn test_backup_ops_serializes_create_backup_now_against_a_concurrent_holder() {
        let (_fixture, state) = seeded("backup_cmd_ops_lock_create");
        assert_serializes_on_backup_ops(&state, || {
            create_backup_now_inner(&state).expect("create_backup_now_inner should succeed");
        });
    }

    #[test]
    fn test_backup_ops_serializes_verify_backup_against_a_concurrent_holder() {
        let (_fixture, state) = seeded("backup_cmd_ops_lock_verify");
        assert_serializes_on_backup_ops(&state, || {
            // The target need not exist — `verify_backup_inner` still has to wait for
            // `backup_ops` before it can even try to read it.
            let _ = verify_backup_inner("backup-does-not-exist.db".to_string(), &state);
        });
    }

    #[test]
    fn test_backup_ops_serializes_restore_backup_against_a_concurrent_holder() {
        let (_fixture, state) = seeded("backup_cmd_ops_lock_restore");
        assert_serializes_on_backup_ops(&state, || {
            // The target need not exist — `restore_backup_inner` still has to wait for
            // `backup_ops` before it can even try to read it (it aborts cleanly afterward).
            let _ = restore_backup_inner("backup-does-not-exist.db".to_string(), &state);
        });
    }

    #[test]
    fn test_restore_closes_an_open_inspection_first() {
        // A restore is about to replace the very file an inspection connection might be
        // reading. Leaving it open would decrypt a second database pointing at a journal
        // state that no longer exists.
        let (_fixture, state) = seeded("backup_cmd_restore_closes_inspection");
        let (db_path, backups_dir) = journal_paths(&state).unwrap();

        let target = {
            let db_state = state.db.lock().unwrap();
            let db = db_state.as_ref().unwrap();
            let ctx = backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.6.6"));
            backup::create_snapshot(db, &ctx, SnapshotTrigger::Manual)
                .unwrap()
                .created()
                .unwrap()
                .file_name
                .clone()
        };

        let inspected = backup::open_snapshot_file(
            &backups_dir,
            &target,
            backup::SnapshotCredential::Password("test".to_string()),
        )
        .unwrap();
        *state.inspection.lock().unwrap() =
            Some(crate::commands::backup_inspect::InspectedSnapshot {
                journal_key: state.paths().unwrap().journal_key,
                store: StoreKind::User,
                file_name: target.clone(),
                db: inspected,
                staged: None,
            });

        restore_backup_inner(target, &state).unwrap();

        assert!(
            state.inspection.lock().unwrap().is_none(),
            "restore must tear down any open inspection connection"
        );
    }

    // ── TODO-0113: reveal_backups_folder never opens the shared `backups/` parent ──────

    /// Two journals sharing one folder: `{root}/mine.db` and `{root}/other.db`, with backups
    /// under `{root}/backups/mine` and `{root}/backups/other`. Returns `mine`'s paths.
    fn shared_folder_layout() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let db_path = root.path().join("mine.db");
        let backups_dir = root.path().join("backups").join("mine");
        std::fs::create_dir_all(&backups_dir).unwrap();
        std::fs::create_dir_all(root.path().join("backups").join("other")).unwrap();
        (root, db_path, backups_dir)
    }

    fn take_snapshot(db_path: &Path, backups_dir: &Path) -> String {
        let db = create_database(db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        let ctx = backup::BackupContext::fixture(db_path, backups_dir, Some("0.6.6"));
        backup::create_snapshot(&db, &ctx, SnapshotTrigger::Manual)
            .unwrap()
            .created()
            .unwrap()
            .file_name
            .clone()
    }

    #[test]
    fn test_reveal_target_selects_the_newest_snapshot_inside_the_journals_folder() {
        let (_root, db_path, backups_dir) = shared_folder_layout();
        let file_name = take_snapshot(&db_path, &backups_dir);

        let target = reveal_target(&backups_dir).unwrap();

        assert_eq!(target, backups_dir.join(&file_name));
        assert_eq!(target.parent(), Some(backups_dir.as_path()));
    }

    #[test]
    fn test_reveal_target_falls_back_to_the_manifest_not_the_directory() {
        let (root, db_path, backups_dir) = shared_folder_layout();
        let file_name = take_snapshot(&db_path, &backups_dir);
        // The manifest outlives its snapshots when they are deleted outside the app.
        std::fs::remove_file(backups_dir.join(&file_name)).unwrap();
        assert!(backups_dir.join(backup::MANIFEST_FILE).is_file());

        let target = reveal_target(&backups_dir).unwrap();

        assert_eq!(target, backups_dir.join(backup::MANIFEST_FILE));
        assert_ne!(target, backups_dir);
        assert!(!target.starts_with(root.path().join("backups").join("other")));
    }

    #[test]
    fn test_reveal_target_refuses_an_empty_folder_rather_than_revealing_it() {
        let (_root, _db_path, backups_dir) = shared_folder_layout();

        assert_eq!(
            reveal_target(&backups_dir).unwrap_err(),
            "There are no backups to show yet"
        );
    }

    #[test]
    fn test_reveal_target_reports_a_missing_folder() {
        let root = tempfile::tempdir().unwrap();

        assert_eq!(
            reveal_target(&root.path().join("backups").join("mine")).unwrap_err(),
            "The backups folder does not exist yet"
        );
    }
}
