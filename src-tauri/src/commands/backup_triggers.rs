//! Where snapshots are taken from, and on which thread.
//!
//! The engine itself lives in `mini-diarium-core`; this module is the app-side wiring that
//! decides *when* it runs. Three rules shape everything here:
//!
//! 1. **A snapshot precedes the risky write, it does not follow it.** Destructive commands
//!    snapshot before they touch the journal, and the schema migration snapshot is taken
//!    inside `db::schema::open` before `apply_pending`.
//! 2. **A snapshot never blocks the UI.** `VACUUM INTO` scales with journal size, and an
//!    image-heavy journal is hundreds of megabytes. Anything on the lock or shutdown path
//!    runs on a background thread.
//! 3. **Every path here serializes on `state.backup_ops`, acquired before `db`.** The same
//!    lock the four IPC backup commands (`commands/backup.rs`) take, in the same order, so a
//!    trigger-path snapshot and an IPC-reachable backup operation can never mutate one
//!    journal's backups directory at the same time. The synchronous triggers
//!    (`snapshot_after_unlock`, `snapshot_before_destructive`) hold the guard for their whole
//!    call. `take_connection_and_snapshot` holds it only for the synchronous hand-off — long
//!    enough to guarantee no IPC command's directory mutation is in flight when it removes the
//!    connection from `state.db` — then releases it; the detached worker
//!    (`snapshot_detached`) acquires its own guard, cloned via `Arc`, immediately before
//!    `create_snapshot` runs, since a `MutexGuard` cannot move onto a spawned thread. No path
//!    here ever holds `db` while waiting for `backup_ops` — see Task F3 in
//!    `docs/backup-adversarial-review-fixes-plan.md` for the call-site audit that established
//!    this is safe.
//!
//! Failure semantics are deliberately asymmetric. A failed snapshot is logged and ignored
//! everywhere except before a schema migration, a master-key rotation and a whole-journal
//! restore. Those three rewrite or replace the journal, so the core aborts them instead — a
//! missing backup is recoverable, a half-rewritten journal is not.

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use log::warn;

use crate::backup::external::BackupLocation;
use crate::backup::{
    BackupContext, FailureRecord, SnapshotOutcome, SnapshotTrigger, UserBackupsDir,
};
use crate::commands::auth::{DiaryState, JournalPaths};
use crate::commands::external_backups::ExternalBackups;
use crate::db::DatabaseConnection;

/// How long shutdown waits for the on-exit snapshot before letting the app close.
///
/// Exceeding it is not a failure to report: the process exits, the in-flight `VACUUM INTO`
/// dies with it leaving only a `.tmp` file (swept on the next run), and the pre-existing
/// snapshot set is untouched. Delaying shutdown further would be the worse outcome.
pub(crate) const SHUTDOWN_SNAPSHOT_BUDGET: Duration = Duration::from_secs(5);

/// Takes a snapshot on the calling thread, logging rather than propagating failure.
///
/// Use this for triggers that must complete *before* the operation continues — the
/// destructive commands. The cost is bounded by the fact that these are rare, explicit,
/// user-initiated actions that already show progress.
pub(crate) fn snapshot_blocking(
    db: &DatabaseConnection,
    ctx: BackupContext,
    trigger: SnapshotTrigger,
) {
    if let Err(e) = crate::backup::create_snapshot(db, &ctx, trigger.clone()) {
        warn!("Snapshot failed on {trigger:?}: {e}");
    }
}

/// One journal, the place of its user backups, and the record of the last failure.
#[derive(Clone)]
pub(crate) struct UserTarget {
    pub db_path: std::path::PathBuf,
    pub location: BackupLocation,
    pub failures: Option<FailureRecord>,
}

/// Takes a user snapshot where the user keeps the backups of the journal.
///
/// The caller holds `backup_ops`, which [`FailureRecord::observe`] needs.
///
/// For a selected folder this writes only to the local queue, so the caller may hold the
/// journal locks. Release them and call [`ExternalBackups::kick_if_pending`] afterwards.
pub(crate) fn take_user_snapshot(
    db: &DatabaseConnection,
    target: &UserTarget,
    enabled: bool,
    trigger: SnapshotTrigger,
) -> Result<SnapshotOutcome, String> {
    let version = Some(env!("CARGO_PKG_VERSION"));
    let db_path = &target.db_path;
    let result = match &target.location {
        BackupLocation::Default(dir) => {
            let user = UserBackupsDir(dir.clone());
            let ctx = BackupContext::user(db_path, &user, version, enabled);
            crate::backup::create_snapshot(db, &ctx, trigger.clone())
        }
        BackupLocation::External(store) => {
            crate::backup::external::stage_snapshot(db, store, db_path, version, trigger.clone())
        }
    };
    if let Some(failures) = &target.failures {
        failures.observe(&result, trigger);
    }
    result
}

/// [`take_user_snapshot`] for an automatic trigger: a failure is logged and not returned.
fn take_automatic_snapshot(db: &DatabaseConnection, target: &UserTarget, trigger: SnapshotTrigger) {
    if let Err(e) = take_user_snapshot(db, target, true, trigger.clone()) {
        warn!("Snapshot failed on {trigger:?}: {e}");
    }
}

fn log_spawn_error(error: std::io::Error) {
    warn!("Failed to spawn detached snapshot thread; dropping connection: {error}");
}

/// Takes a snapshot for an unlocked journal without blocking the caller.
///
/// The connection is **moved** onto the worker thread rather than shared. That is what makes
/// this safe on the lock path: `lock_diary` takes the handle out of `DiaryState` first, so
/// the backend is already locked — no command can reach the journal — while the snapshot
/// finishes against the handle the worker now owns and drops.
///
/// `backup_ops` is a clone of `state.backup_ops`, not a borrow of `state` — a `MutexGuard`
/// cannot move onto this thread, so the worker acquires its own guard on the same underlying
/// lock immediately before `create_snapshot`, serializing against the four IPC backup
/// commands exactly as every other trigger path does.
///
/// Returns a receiver that fires when the snapshot finishes, so a caller with a deadline
/// (shutdown) can wait on it. Callers with no deadline drop it.
pub(crate) fn snapshot_detached(
    db: DatabaseConnection,
    target: UserTarget,
    trigger: SnapshotTrigger,
    backup_ops: Arc<Mutex<()>>,
    external: ExternalBackups,
) -> mpsc::Receiver<()> {
    let (tx, rx) = mpsc::channel();

    let _ = std::thread::Builder::new()
        .name("lock-snapshot".to_string())
        .spawn(move || {
            // Best-effort, like every other trigger path: a poisoned lock abandons only this
            // snapshot attempt (already logged as a warning), never the operation that triggered
            // it — which here has already returned to its caller by the time this thread runs.
            if let Ok(_backup_ops) = backup_ops.lock() {
                // The journal can be removed before this thread gets the lock. A backup for its
                // selected folder would then write the deleted local queue again.
                let removed = target
                    .location
                    .external()
                    .is_some_and(|store| external.is_removed(store.journal_id()));
                if !removed {
                    take_automatic_snapshot(&db, &target, trigger);
                }
            } else {
                warn!("backup_ops lock poisoned; skipping the detached snapshot on {trigger:?}");
            }
            // `db` drops here, closing the connection and zeroizing the master key.
            drop(db);
            // Only starts the copy. Exit waits for the local part and not for the folder; the
            // next start copies what still waits.
            if let Some(store) = target.location.external() {
                external.kick_if_pending(store);
            }
            let _ = tx.send(());
        })
        // Thread was not spawned; `db` and `tx` were moved into the closure and dropped inside
        // `Builder::spawn`, closing the connection and signaling `rx` via disconnect.
        .map_err(log_spawn_error);

    rx
}

/// Removes the journal handle from `state` and snapshots it on a background thread.
///
/// This is the lock/exit primitive. `None` means the journal was already locked.
/// `Some(rx)` is a receiver that fires once the connection has been dropped.
///
/// A poisoned state mutex never blocks a lock: the master key must not stay in memory
/// because some thread panicked. Each guard is recovered with `PoisonError::into_inner`. If
/// any of them was poisoned, the connection is dropped on this thread with no snapshot —
/// a poisoned `db_path`/`backups_dir` pair may not match each other — and `rx` has already
/// fired. The `db` poison is cleared once the value is `None`, which is always consistent,
/// so the journal can be unlocked again. `backup_ops` and the path mutexes keep their poison,
/// so later locks also skip the snapshot and the backup commands fail until the app restarts.
///
/// `backup_ops` is acquired **before** `db_path`, matching the order every IPC backup command
/// uses. Holding it through the connection hand-off guarantees no IPC command's directory
/// mutation is in flight the instant `state.db` goes to `None`; it is released as soon as the
/// hand-off is done; see the module-level doc for why the detached worker then acquires its
/// own clone of the same lock rather than receiving this guard.
///
/// Each state guard below (other than `backup_ops`, held for the whole function) is a
/// temporary that drops at the end of its own statement, so this function never holds two
/// `DiaryState` state-content locks at once alongside `backup_ops`. That is what keeps its
/// `backup_ops` → `db_path` → `backups_dir` → `db` acquisition order safe alongside
/// `snapshot_after_unlock` / `snapshot_before_destructive`, which use the same
/// `backup_ops` → `db` order: reusing a guard here (e.g. to avoid the `.clone()`s) would hold
/// two state-content locks at once and open an ABBA deadlock against those two functions.
pub(crate) fn take_connection_and_snapshot(
    state: &DiaryState,
    trigger: SnapshotTrigger,
) -> Option<mpsc::Receiver<()>> {
    take_connection_and_snapshot_if_session(state, trigger, None, None)
}

/// Like [`take_connection_and_snapshot`], but when `expected_session` is `Some(id)`, takes
/// the connection only if the currently open database has `session_id() == id`.
///
/// Preserves the exact `backup_ops → paths → db` lock order and leaves any newer session
/// untouched when the check does not match. If `connection_taken` is provided, sets it to
/// `true` immediately after `db_guard.take()` succeeds so callers can distinguish a post-take
/// panic from a session mismatch.
pub(crate) fn take_connection_and_snapshot_if_session(
    state: &DiaryState,
    trigger: SnapshotTrigger,
    expected_session: Option<u64>,
    connection_taken: Option<&std::sync::atomic::AtomicBool>,
) -> Option<mpsc::Receiver<()>> {
    let mut poisoned = false;

    if expected_session.is_none() {
        state.searches.cancel();
    }
    let backup_ops = state.backup_ops.lock().unwrap_or_else(|e| {
        poisoned = true;
        e.into_inner()
    });

    let paths = state
        .paths
        .lock()
        .unwrap_or_else(|e| {
            poisoned = true;
            e.into_inner()
        })
        .clone();

    let mut db_guard = state.db.lock().unwrap_or_else(|e| {
        poisoned = true;
        e.into_inner()
    });
    if let Some(expected) = expected_session {
        if db_guard.as_ref().map(|db| db.session_id()) != Some(expected) {
            return None;
        }
    }
    let taken = db_guard.take();
    drop(db_guard);
    // `None` is a consistent value whatever the panicking thread was doing.
    // Why the allow: `.clippy.toml` says MSRV 1.75, but tauri 2.12 already needs Rust 1.90,
    // and `clear_poison` is stable since 1.77.
    #[allow(clippy::incompatible_msrv)]
    state.db.clear_poison();
    let db = taken?;
    if let Some(flag) = connection_taken {
        flag.store(true, std::sync::atomic::Ordering::Release);
    }
    if expected_session.is_some() {
        state.searches.cancel();
    }

    // The connection is already out of `state.db` — any IPC backup command still waiting on
    // `backup_ops` will now fail its own unlocked-state check instead of interleaving with the
    // detached snapshot below, so this guard's job is done.
    drop(backup_ops);

    let Some(target) = automatic_target(state, paths, poisoned) else {
        // Close SQLite and zeroize the key before signalling completion.
        drop(db);
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(());
        return Some(rx);
    };

    Some(snapshot_detached(
        db,
        target,
        trigger,
        Arc::clone(&state.backup_ops),
        state.external.clone(),
    ))
}

fn automatic_target(state: &DiaryState, paths: JournalPaths, poisoned: bool) -> Option<UserTarget> {
    if poisoned {
        warn!("A journal state lock was poisoned; locked without a snapshot");
        return None;
    }
    crate::config::user_backups_enabled(&state.app_data_dir, paths.journal_id.as_deref())
        .then(|| paths.user_target(&state.app_data_dir))
}

/// Snapshots the journal just unlocked, on the calling thread.
///
/// Runs synchronously because the unlock command has already returned the journal to the
/// user's control by this point only in the backend sense — the frontend is still waiting on
/// the invoke. In practice the dedup and interval rules mean this does no work at all on the
/// overwhelming majority of unlocks, and when it does, it is the one moment where the user
/// is already expecting the journal to be busy.
///
/// A failure here is logged and swallowed: never block an unlock on a backup.
pub(crate) fn snapshot_after_unlock(state: &DiaryState) {
    // The copy to a selected folder starts after the journal locks are released.
    let selected = snapshot_after_unlock_locally(state);
    selected
        .iter()
        .for_each(|store| state.external.kick_if_pending(store));
}

fn snapshot_after_unlock_locally(state: &DiaryState) -> Option<crate::backup::ExternalStore> {
    let Ok(_backup_ops) = state.backup_ops.lock() else {
        warn!("Journal state lock failed; skipping the post-unlock snapshot");
        return None;
    };

    let Ok(db_state) = state.db.lock() else {
        warn!("Journal state lock failed; skipping the post-unlock snapshot");
        return None;
    };
    let db = db_state.as_ref()?;

    let Ok(paths) = state.paths() else {
        warn!("State lock failed; skipping the post-unlock snapshot");
        return None;
    };
    let target = automatic_target(state, paths, false)?;
    take_automatic_snapshot(db, &target, SnapshotTrigger::Unlock);
    target.location.external().cloned()
}

/// Snapshots the currently unlocked journal, if any, before a destructive command runs.
///
/// A locked journal is not an error: there is nothing open to snapshot, and the destructive
/// command is free to proceed.
pub(crate) fn snapshot_before_destructive(state: &DiaryState, operation: &'static str) {
    let Ok(_backup_ops) = state.backup_ops.lock() else {
        warn!("Journal state lock failed; skipping the pre-{operation} snapshot");
        return;
    };

    let Ok(inspection) = state.inspection.lock() else {
        return;
    };
    let protected: Vec<_> = inspection
        .iter()
        .filter(|open| open.store == crate::backup::StoreKind::Safety)
        .map(|open| open.file_name.as_str())
        .collect();
    let Ok(db_state) = state.db.lock() else {
        warn!("Journal state lock failed; skipping the pre-{operation} snapshot");
        return;
    };
    let Some(db) = db_state.as_ref() else { return };

    let Ok(crate::commands::auth::JournalPaths {
        db_path,
        safety_backups: backups_dir,
        ..
    }) = state.paths()
    else {
        warn!("State lock failed; skipping the pre-{operation} snapshot");
        return;
    };

    let safety = crate::backup::SafetyBackupsDir::from_path(backups_dir);
    snapshot_blocking(
        db,
        BackupContext::safety(
            &db_path,
            &safety,
            Some(env!("CARGO_PKG_VERSION")),
            &protected,
        ),
        SnapshotTrigger::destructive(operation),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::auth::test_helpers::make_state;
    use crate::db::{create_database, insert_entry, DiaryEntry};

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

    #[test]
    fn cancellation_frees_the_scan_guard_for_a_dirty_save_before_lock() {
        use crate::commands::auth::with_unlocked_db;
        use crate::commands::entries::{save_entry_inner, EditorSession};
        use std::sync::mpsc::channel;

        let (_fixture, state, path, backups) = make_state("scan_save_lock");
        let password = rand::random::<u128>().to_string();
        let db = create_database(&path, password.clone()).unwrap();
        let id = insert_entry(&db, &entry("Seed")).unwrap();
        let original_session = db.session_id().to_string();
        let session = EditorSession::try_from(original_session.clone()).unwrap();
        *state.db.lock().unwrap() = Some(db);

        let generation = state.searches.current();
        let (entered, scanning) = channel();
        let (release, stalled) = channel();
        let (started, queued) = channel();
        let limit = Duration::from_secs(10);
        let shared = &state;
        std::thread::scope(|scope| {
            let scan = scope.spawn(move || {
                with_unlocked_db(shared, |db| {
                    let first = std::cell::Cell::new(true);
                    crate::search::search_entries_cancellable(db, "Seed", || {
                        if first.replace(false) {
                            entered.send(()).unwrap();
                            stalled.recv_timeout(limit).unwrap();
                        }
                        shared.searches.current() != generation
                    })
                })
            });
            scanning.recv_timeout(limit).unwrap();
            let save = scope.spawn(move || {
                assert!(shared.db.try_lock().is_err());
                started.send(()).unwrap();
                save_entry_inner(id, "Updated", "body", None, session, shared)
            });
            queued.recv_timeout(limit).unwrap();
            state.searches.cancel();
            release.send(()).unwrap();
            assert_eq!(scan.join().unwrap().unwrap_err(), "Search cancelled");
            assert!(matches!(
                save.join().unwrap(),
                Ok(crate::db::SaveOutcome::Saved)
            ));
        });
        let done = take_connection_and_snapshot(&state, SnapshotTrigger::Lock).unwrap();
        assert!(state.db.lock().unwrap().is_none());
        done.recv_timeout(limit).unwrap();
        let reopened = crate::db::open_database(&path, password, backups).unwrap();
        assert_eq!(
            crate::db::get_entry_by_id(&reopened, id)
                .unwrap()
                .unwrap()
                .title,
            "Updated"
        );
        assert_ne!(reopened.session_id().to_string(), original_session);
    }

    #[test]
    fn test_taking_the_connection_locks_the_journal_before_the_snapshot_finishes() {
        let (_fixture, state, db_path, _backups) = make_state("snapshot_takes_conn");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        *state.db.lock().unwrap() = Some(db);

        let done = take_connection_and_snapshot(&state, SnapshotTrigger::Lock)
            .expect("an unlocked journal yields a receiver");

        // The security-relevant assertion: the backend is locked the instant the call
        // returns, not once the snapshot completes.
        assert!(
            state.db.lock().unwrap().is_none(),
            "the journal must be unreachable to commands while the snapshot is in flight"
        );

        done.recv_timeout(Duration::from_secs(30)).unwrap();

        let backups_dir = state.paths.lock().unwrap().user_backups.clone();
        let snapshots = crate::backup::list_snapshots(&backups_dir).unwrap();
        assert_eq!(snapshots.len(), 1);
        assert!(snapshots[0].verified);
        assert_eq!(snapshots[0].trigger, SnapshotTrigger::Lock);
    }

    #[test]
    fn test_taking_the_connection_of_a_locked_journal_is_a_no_op() {
        let (_fixture, state, _db_path, _backups) = make_state("snapshot_locked");
        assert!(take_connection_and_snapshot(&state, SnapshotTrigger::Lock).is_none());
    }

    fn poison<T: Send>(mutex: &std::sync::Mutex<T>) {
        let result = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = mutex.lock().unwrap();
                    panic!("deliberately poisoning this mutex for a test");
                })
                .join()
        });
        assert!(result.is_err(), "the spawned thread should have panicked");
    }

    /// An unlocked journal whose `poisoned` mutex was poisoned by a panicking thread must
    /// still lock: no connection left in `state.db`, the `db` poison cleared so the journal
    /// can be unlocked again, the receiver already fired, and no snapshot written.
    fn assert_lock_survives_poison(name: &str, poisoned: impl FnOnce(&DiaryState)) {
        let (_fixture, state, db_path, backups_dir) = make_state(name);
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        *state.db.lock().unwrap() = Some(db);

        poisoned(&state);
        // Unlock and lock must both skip snapshots when the state cannot be trusted.
        snapshot_after_unlock(&state);

        let done = take_connection_and_snapshot(&state, SnapshotTrigger::Lock)
            .expect("an unlocked journal yields a receiver, even with a poisoned mutex");
        done.recv_timeout(Duration::from_secs(5))
            .expect("the receiver must fire");

        let db_state = state.db.lock().expect("the db poison must be cleared");
        assert!(db_state.is_none(), "the connection must be gone");
        drop(db_state);
        assert!(
            crate::backup::list_snapshots(&backups_dir)
                .unwrap_or_default()
                .is_empty(),
            "no snapshot may be taken from poisoned state"
        );

        // The journal can be unlocked again.
        *state.db.lock().unwrap() =
            Some(create_database(db_path.with_file_name("again.db"), "test".to_string()).unwrap());
    }

    #[test]
    fn test_lock_takes_the_connection_from_a_poisoned_db_mutex() {
        assert_lock_survives_poison("poison_db", |state| poison(&state.db));
    }

    #[test]
    fn test_lock_takes_the_connection_when_backup_ops_is_poisoned() {
        assert_lock_survives_poison("poison_backup_ops", |state| poison(&state.backup_ops));
    }

    #[test]
    fn test_snapshot_detached_skips_snapshot_when_backup_ops_is_poisoned() {
        let (_fixture, state, db_path, backups_dir) = make_state("detached_poison_backup_ops");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        poison(&state.backup_ops);

        let done = snapshot_detached(
            db,
            state.paths().unwrap().user_target(&state.app_data_dir),
            SnapshotTrigger::Lock,
            Arc::clone(&state.backup_ops),
            state.external.clone(),
        );
        done.recv_timeout(Duration::from_secs(5))
            .expect("the receiver must fire even when backup_ops is poisoned");
        assert!(
            crate::backup::list_snapshots(&backups_dir)
                .unwrap_or_default()
                .is_empty(),
            "no snapshot may be taken when backup_ops is poisoned"
        );
    }

    #[test]
    fn test_lock_drops_the_connection_without_a_snapshot_when_db_path_is_poisoned() {
        assert_lock_survives_poison("poison_db_path", |state| poison(&state.paths));
    }

    #[test]
    fn test_lock_drops_the_connection_without_a_snapshot_when_backups_dir_is_poisoned() {
        assert_lock_survives_poison("poison_backups_dir", |state| poison(&state.paths));
    }

    #[test]
    fn test_destructive_snapshot_runs_before_the_operation_and_is_verified() {
        let (_fixture, state, db_path, backups_dir) = make_state("snapshot_destructive");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Before reset")).unwrap();
        *state.db.lock().unwrap() = Some(db);

        snapshot_before_destructive(&state, "reset_diary");

        assert!(crate::backup::list_snapshots(&backups_dir)
            .unwrap()
            .is_empty());
        let snapshots =
            crate::backup::list_snapshots(&state.paths().unwrap().safety_backups).unwrap();
        assert_eq!(snapshots.len(), 1, "a destructive command took no snapshot");
        assert!(snapshots[0].verified);
        assert_eq!(snapshots[0].entry_count, Some(1));
        assert_eq!(
            snapshots[0].trigger,
            SnapshotTrigger::destructive("reset_diary")
        );
        assert_eq!(
            snapshots[0].app_version.as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn test_destructive_snapshot_on_a_locked_journal_is_a_no_op() {
        let (_fixture, state, _db_path, backups_dir) = make_state("snapshot_destructive_locked");
        snapshot_before_destructive(&state, "reset_diary");
        assert!(crate::backup::list_snapshots(&backups_dir)
            .unwrap()
            .is_empty());
    }

    // ── Task F3: trigger paths serialize on `backup_ops` alongside the four IPC commands ──

    #[test]
    fn test_backup_ops_serializes_unlock_and_destructive_triggers() {
        use crate::commands::auth::test_helpers::assert_serializes_on_backup_ops;

        let (_fixture, state, db_path, _backups) = make_state("trigger_ops_lock_unlock");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        *state.db.lock().unwrap() = Some(db);

        assert_serializes_on_backup_ops(&state, || {
            snapshot_after_unlock(&state);
        });

        let (_fixture2, state2, db_path2, _backups2) = make_state("trigger_ops_lock_destructive");
        let db2 = create_database(&db_path2, "test".to_string()).unwrap();
        insert_entry(&db2, &entry("Seed")).unwrap();
        *state2.db.lock().unwrap() = Some(db2);

        assert_serializes_on_backup_ops(&state2, || {
            snapshot_before_destructive(&state2, "test_operation");
        });
    }

    #[test]
    fn test_backup_ops_serializes_detached_lock_snapshot() {
        use crate::commands::auth::test_helpers::assert_serializes_on_backup_ops;

        let (_fixture, state, db_path, _backups) = make_state("trigger_ops_lock_detached");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();

        // Calls `snapshot_detached` directly, bypassing `take_connection_and_snapshot`'s own
        // synchronous `backup_ops` gate entirely (that gate is proven separately by
        // `test_backup_ops_serializes_unlock_and_destructive_triggers`'s sibling coverage and
        // `test_lock_snapshot_waits_for_delete_after_the_unlocked_check` below). By the time a real
        // caller's synchronous hand-off has returned, any concurrent IPC holder it raced
        // against is already gone — so isolating this call is what proves the *detached
        // worker's own* guard acquisition, not the synchronous hand-off, is what serializes
        // it against a holder that starts only after the hand-off finished.
        assert_serializes_on_backup_ops(&state, || {
            let rx = snapshot_detached(
                db,
                state.paths().unwrap().user_target(&state.app_data_dir),
                SnapshotTrigger::Lock,
                Arc::clone(&state.backup_ops),
                state.external.clone(),
            );
            rx.recv_timeout(Duration::from_secs(30))
                .expect("the detached snapshot never completed");
        });
    }

    #[test]
    fn test_lock_snapshot_waits_for_delete_after_the_unlocked_check() {
        let (_fixture, state, db_path, backups_dir) = make_state("lock_waits_for_delete");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        let file_name = {
            let ctx =
                crate::backup::BackupContext::fixture(&db_path, &backups_dir, Some("0.0.0-test"));
            crate::backup::create_snapshot(&db, &ctx, SnapshotTrigger::Manual)
                .unwrap()
                .created()
                .unwrap()
                .file_name
                .clone()
        };
        *state.db.lock().unwrap() = Some(db);

        let (holder_ready_tx, holder_ready_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (probe_done_tx, probe_done_rx) = mpsc::channel::<()>();

        let state_ref = &state;
        let backups_dir_ref = &backups_dir;
        let delete_target = file_name.clone();

        std::thread::scope(|scope| {
            // Stands in for `delete_backup_inner` paused right after its own unlocked check:
            // it holds the *real* `backup_ops` lock and, once cued, performs the exact same
            // real deletion `delete_backup_inner` itself would — through the same core call —
            // rather than a synthetic timing delay.
            scope.spawn(move || {
                let _guard = state_ref.backup_ops.lock().unwrap();
                holder_ready_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                crate::backup::delete_snapshot(backups_dir_ref, &delete_target).unwrap();
            });

            holder_ready_rx
                .recv()
                .expect("the delete stand-in must signal it holds backup_ops");

            scope.spawn(move || {
                let rx = take_connection_and_snapshot(state_ref, SnapshotTrigger::Lock)
                    .expect("an unlocked journal yields a receiver");
                rx.recv_timeout(Duration::from_secs(30))
                    .expect("the lock snapshot never completed");
                let _ = probe_done_tx.send(());
            });

            let completed_while_deleting = probe_done_rx.recv_timeout(Duration::from_millis(300));

            // Release before asserting, for the same reason `assert_serializes_on_backup_ops`
            // does: an unwinding panic here still joins the scoped threads, and a still-blocked
            // delete stand-in would hang the test instead of failing it.
            release_tx
                .send(())
                .expect("the delete stand-in must still be waiting to release");

            assert!(
                completed_while_deleting.is_err(),
                "the lock snapshot completed while the delete stand-in still held backup_ops"
            );

            probe_done_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("the lock snapshot never completed after backup_ops was released");
        });

        // No manifest corruption from the interleaving: the directory (and its manifest) are
        // still fully readable, and hold at most the one snapshot the lock-trigger may have
        // taken after the delete completed. This does not assert on the file *name*: a
        // same-second retry can legitimately reuse the just-deleted name (`snapshot_file_name`
        // only avoids collisions against files that currently exist), so name identity is not
        // itself proof of a corrupted or resurrected old snapshot.
        let listed = crate::backup::list_snapshots(&backups_dir)
            .expect("the manifest must still be readable after the interleaving");
        assert!(
            listed.len() <= 1,
            "expected at most one snapshot (the possible post-delete lock snapshot), found {}",
            listed.len()
        );
    }

    /// An unlocked registered journal whose next snapshot fails, in a backups folder that can be
    /// read but does not accept a manifest. That is what a read-only folder looks like.
    fn unwritable_backups(
        name: &str,
    ) -> (crate::commands::auth::test_helpers::TestFixture, DiaryState) {
        let (fixture, state, db_path, backups_dir) = make_state(name);
        // With a wrong key, the check of the new snapshot cannot decrypt the entry and refuses it.
        let key = crate::crypto::cipher::Key::from_slice(&[9u8; 32]).unwrap();
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        let db = db.with_key(key);
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        std::fs::write(
            state.app_data_dir.join("config.json"),
            r#"{"journals":[{"id":"test","name":"Test","path":"."}]}"#,
        )
        .unwrap();
        state
            .select_paths(db_path, backups_dir.clone(), Some("test".into()))
            .unwrap();
        // A folder in the place of the temporary manifest makes every save of it fail.
        std::fs::create_dir_all(backups_dir.join("manifest.json.tmp")).unwrap();
        *state.db.lock().unwrap() = Some(db);
        (fixture, state)
    }

    fn last_failure(state: &DiaryState) -> Option<crate::backup::BackupFailure> {
        let health = crate::commands::backup::get_backup_health_inner(state).unwrap();
        assert!(health.directory_accessible);
        let overview = crate::commands::backup::backup_overview(state).unwrap();
        assert_eq!(overview.user.health.last_failure, health.last_failure);
        health.last_failure
    }

    #[test]
    fn test_a_failure_in_an_unwritable_folder_is_shown_until_a_backup_works() {
        let (_fixture, state) = unwritable_backups("failure_unwritable");
        let paths = state.paths().unwrap();
        assert!(last_failure(&state).is_none());

        take_connection_and_snapshot(&state, SnapshotTrigger::Lock)
            .unwrap()
            .recv_timeout(Duration::from_secs(30))
            .unwrap();

        // The folder itself knows nothing about the failure.
        let health = crate::backup::backup_health(&paths.user_backups, &paths.db_path);
        assert!(health.last_failure.is_none() && health.directory_accessible);
        // A new state stands for a restarted app with a locked journal.
        let restarted = DiaryState::new(
            paths.db_path.clone(),
            paths.user_backups.clone(),
            state.app_data_dir.clone(),
        );
        restarted
            .select_paths(
                paths.db_path.clone(),
                paths.user_backups.clone(),
                Some("test".into()),
            )
            .unwrap();
        assert_eq!(
            last_failure(&restarted).unwrap().trigger,
            SnapshotTrigger::Lock
        );

        let db = crate::db::open_database(
            &paths.db_path,
            "test".to_string(),
            paths.safety_backups.as_path(),
        )
        .unwrap();
        *restarted.db.lock().unwrap() = Some(db);
        crate::commands::backup::create_backup_now_inner(&restarted).unwrap();
        assert!(last_failure(&restarted).is_none());
    }

    #[test]
    fn test_the_failure_record_goes_away_with_the_backups_and_with_the_journal() {
        let (_fixture, state) = unwritable_backups("failure_cleanup");
        let app = state.app_data_dir.clone();
        let record = state.paths().unwrap().failure_record(&app).unwrap();

        snapshot_after_unlock(&state);
        assert_eq!(record.latest().unwrap().trigger, SnapshotTrigger::Unlock);
        crate::config::set_user_backups_enabled(&app, "test", false).unwrap();
        // The blocking folder is not a file of the engine, so the deletion needs it gone.
        std::fs::remove_dir(
            state
                .paths()
                .unwrap()
                .user_backups
                .join("manifest.json.tmp"),
        )
        .unwrap();
        crate::commands::backup::delete_user_backups_inner("test", &state).unwrap();
        assert!(record.latest().is_none());

        assert!(crate::commands::backup::create_backup_now_inner(&state).is_err());
        assert!(record.latest().is_some());
        crate::commands::auth::remove_registration("test", false, 0, &state, || Ok(())).unwrap();
        assert!(record.latest().is_none());
    }

    #[test]
    fn test_a_failure_stays_with_the_folder_of_the_journal_that_moved_away() {
        let (_fixture, state) = unwritable_backups("failure_move");
        let old = state.paths().unwrap().user_target(&state.app_data_dir);
        let new_dir = tempfile::tempdir().unwrap();
        // The move locks the journal, and the backup of that lock fails in the old folder.
        crate::commands::auth::change_diary_directory_with_auto_lock_inner(
            new_dir.path().to_str().unwrap(),
            &state,
            false,
        )
        .unwrap();
        let failures = old.failures.unwrap();
        assert!(failures.latest().is_some());
        assert!(last_failure(&state).is_none());

        // A backup that started before the move can also fail after it.
        failures.observe(&Err("late".into()), SnapshotTrigger::Lock);
        assert!(last_failure(&state).is_none());
    }

    /// The deletion cannot remove a file that another program holds open.
    #[cfg(windows)]
    #[test]
    fn test_an_incomplete_deletion_keeps_the_failure() {
        use std::os::windows::fs::OpenOptionsExt;
        let (_fixture, state) = unwritable_backups("failure_incomplete_delete");
        let paths = state.paths().unwrap();
        snapshot_after_unlock(&state);
        assert!(last_failure(&state).is_some());
        let _held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(paths.user_backups.join("backup-2026-01-02-03h04.db"))
            .unwrap();

        crate::config::set_user_backups_enabled(&state.app_data_dir, "test", false).unwrap();
        let summary = crate::commands::backup::delete_user_backups_inner("test", &state).unwrap();
        assert_eq!(summary.failed, 1);
        let record = paths.failure_record(&state.app_data_dir).unwrap();
        assert!(record.latest().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn test_a_failure_in_a_read_only_folder_is_shown() {
        use std::os::unix::fs::PermissionsExt;
        let (_fixture, state) = unwritable_backups("failure_read_only");
        let paths = state.paths().unwrap();
        std::fs::remove_dir(paths.user_backups.join("manifest.json.tmp")).unwrap();
        let db = crate::db::open_database(
            &paths.db_path,
            "test".to_string(),
            paths.safety_backups.as_path(),
        )
        .unwrap();
        *state.db.lock().unwrap() = Some(db);

        let set = |mode| {
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&paths.user_backups, permissions).unwrap();
        };
        set(0o500);
        // The root user can write to every folder, so the check has no meaning there.
        let probe = paths.user_backups.join("probe");
        let is_root = std::fs::write(&probe, b"").is_ok();
        snapshot_after_unlock(&state);
        // Restore first, so that a failed check does not stop the removal of the folder.
        set(0o700);
        if is_root {
            return;
        }
        assert!(crate::backup::list_snapshots(&paths.user_backups)
            .unwrap()
            .is_empty());
        assert_eq!(
            last_failure(&state).unwrap().trigger,
            SnapshotTrigger::Unlock
        );
    }

    #[test]
    fn test_trigger_and_ipc_backup_ops_lock_order_completes_after_release() {
        let (_fixture, state, db_path, _backups) = make_state("trigger_ipc_lock_order");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        insert_entry(&db, &entry("Seed")).unwrap();
        *state.db.lock().unwrap() = Some(db);
        let state = Arc::new(state);

        // Race a trigger-path snapshot against an IPC-reachable one on independent, unscoped
        // threads. Both take `backup_ops` before `db`, in the same order, so however the
        // scheduler interleaves them, both must finish — a regression to the opposite order on
        // either side would deadlock instead. Plain `thread::spawn` (not a scoped join) is
        // what lets a bounded `recv_timeout` fail this test instead of hanging the process:
        // a scoped join would itself wait forever for a genuinely deadlocked thread.
        let (trigger_tx, trigger_rx) = mpsc::channel::<()>();
        let (ipc_tx, ipc_rx) = mpsc::channel::<()>();

        {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                snapshot_before_destructive(&state, "test_operation");
                let _ = trigger_tx.send(());
            });
        }
        {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                let _ = crate::commands::backup::create_backup_now_inner(&state);
                let _ = ipc_tx.send(());
            });
        }

        trigger_rx.recv_timeout(Duration::from_secs(5)).expect(
            "the trigger-path snapshot never completed — possible backup_ops/db lock-order \
                 regression",
        );
        ipc_rx.recv_timeout(Duration::from_secs(5)).expect(
            "the IPC snapshot never completed — possible backup_ops/db lock-order regression",
        );
    }
}
