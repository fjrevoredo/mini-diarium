use crate::db::DatabaseConnection;
use log::{info, warn};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State, Wry};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JournalPaths {
    pub journal_id: Option<String>,
    pub journal_key: String,
    pub db_path: PathBuf,
    pub user_backups: PathBuf,
    pub safety_backups: PathBuf,
}

impl JournalPaths {
    fn build(
        app: &Path,
        db_path: PathBuf,
        user_backups: PathBuf,
        journal_id: Option<String>,
    ) -> Result<Self, String> {
        let journal_key = if db_path == DiaryState::placeholder_paths(app).0 {
            NO_ACTIVE_JOURNAL.into()
        } else {
            crate::backup::journal_key(journal_id.as_deref())?
        };
        let safety_backups = app.join("safety").join(&journal_key);
        Ok(Self {
            journal_id,
            journal_key,
            db_path,
            user_backups,
            safety_backups,
        })
    }
}

/// Shared state for the database connection
pub struct DiaryState {
    pub(crate) searches: super::search::SearchGeneration,
    pub db: Mutex<Option<DatabaseConnection>>,
    pub(crate) paths: Mutex<JournalPaths>,
    /// App data directory — always the fixed system location, used for config.json.
    /// Never changes after startup, so no Mutex needed.
    pub app_data_dir: PathBuf,
    /// A snapshot opened read-only for inspection — a **second** decrypted database with a
    /// **second** master key, held apart from `db` and never registered as a journal.
    ///
    /// It lives here rather than in its own managed state so that locking the journal tears
    /// it down automatically: every lock path funnels through [`lock_diary_inner_with`], and
    /// an invariant enforced by the call graph does not depend on a future caller
    /// remembering a second teardown.
    pub inspection: Mutex<Option<crate::commands::backup_inspect::InspectedSnapshot>>,
    /// Serializes every backups-directory-mutating path — the four IPC-reachable backup
    /// commands (`create_backup_now`, `verify_backup`, `delete_backup`, `restore_backup`) and
    /// the trigger paths in `commands/backup_triggers.rs` (unlock, lock, shutdown, and
    /// destructive-operation snapshots) — against each other, so no two filesystem mutations
    /// against one journal's backups directory can interleave.
    ///
    /// Acquired **before** `db` everywhere: `backup_ops` → `db` is the only lock order used
    /// against these two. `Arc`-wrapped because the lock-time and shutdown snapshots run on a
    /// detached thread that owns a moved `DatabaseConnection` rather than a borrow of
    /// `DiaryState` — a `MutexGuard` cannot cross that move, so the detached worker clones this
    /// `Arc` and acquires its own guard immediately before writing. See Task F3 in
    /// `docs/backup-adversarial-review-fixes-plan.md`.
    pub backup_ops: Arc<Mutex<()>>,
}

/// Last component of the placeholder paths used when no saved journal is usable on this host.
///
/// The NUL byte makes it a name that no journal can have: `validate_db_filename` refuses
/// control characters on every host, so no registered journal's database path can equal the
/// placeholder. No operating system accepts NUL in a path, so the standard library refuses
/// any file operation on it and nothing can be created there.
const NO_ACTIVE_JOURNAL: &str = "no-active-journal\0";

impl DiaryState {
    pub(crate) fn paths(&self) -> Result<JournalPaths, String> {
        self.paths
            .lock()
            .map(|p| p.clone())
            .map_err(|_| "Journal state lock failed".into())
    }
    pub(crate) fn publish(&self, paths: JournalPaths) -> Result<(), String> {
        *self.paths.lock().map_err(|_| "Journal state lock failed")? = paths;
        Ok(())
    }
    pub(crate) fn select_paths(
        &self,
        db: PathBuf,
        user: PathBuf,
        id: Option<String>,
    ) -> Result<(), String> {
        self.publish(JournalPaths::build(&self.app_data_dir, db, user, id)?)
    }
    pub fn new(db_path: PathBuf, backups_dir: PathBuf, app_data_dir: PathBuf) -> Self {
        Self {
            searches: Default::default(),
            db: Mutex::new(None),
            paths: Mutex::new(
                JournalPaths::build(&app_data_dir, db_path, backups_dir, None)
                    .expect("Unregistered key is constant"),
            ),
            app_data_dir,
            inspection: Mutex::new(None),
            backup_ops: Arc::new(Mutex::new(())),
        }
    }

    /// The database path and backups folder startup uses when the saved active journal has a
    /// filename that is not valid on this host. It belongs to no journal, and
    /// [`Self::ensure_journal_selected`] refuses to create or open a database there.
    pub fn placeholder_paths(app_data_dir: &Path) -> (PathBuf, PathBuf) {
        (
            app_data_dir.join(NO_ACTIVE_JOURNAL),
            app_data_dir.join("backups").join(NO_ACTIVE_JOURNAL),
        )
    }

    /// Refuses to create or open `db_path` when it is the startup placeholder, so a create or
    /// unlock request while no journal is selected gets a clear error.
    pub(crate) fn ensure_journal_selected(&self, db_path: &Path) -> Result<(), String> {
        if db_path == Self::placeholder_paths(&self.app_data_dir).0 {
            return Err("No journal selected".to_string());
        }
        Ok(())
    }
}

#[derive(Clone, serde::Serialize)]
struct JournalLockedEventPayload {
    reason: String,
}

/// How long a caller is willing to stay in `lock_diary_inner_with`.
pub(crate) enum LockCompletion {
    /// Return as soon as the journal is unreachable. The `Lock` snapshot finishes in the
    /// background. Correct for every user-facing lock, where responsiveness is the point.
    Detached,
    /// Additionally wait for the background snapshot to close the database file.
    ///
    /// Required by callers that touch `diary.db` on the filesystem immediately afterwards —
    /// moving it or deleting it. On Windows an open SQLite handle makes both fail outright
    /// (`os error 32`), so "locked" is not a strong enough guarantee for them: they need
    /// "closed".
    AwaitFileRelease,
}

/// Locks the journal, taking a `Lock`-triggered snapshot on the way out.
///
/// The connection is handed to a background thread rather than dropped, so the snapshot runs
/// against a handle no command can reach: `DiaryState.db` is `None` the moment the handle is
/// taken, which is what "locked" means to every other code path. The snapshot then finishes
/// and drops the connection, zeroizing the master key.
///
/// This covers all three auto-lock paths (idle timer, OS session lock, focus loss) because
/// every one of them funnels through here.
fn lock_diary_inner_with(state: &DiaryState, completion: LockCompletion) -> Result<bool, String> {
    state.searches.cancel();
    // First, and unconditionally: a snapshot opened for inspection holds a decrypted database
    // and a master key of its own, and locking the journal while that stays open would leave
    // the app's content readable behind a locked screen. This runs before the early return
    // below, so it covers the already-locked case a journal switch produces.
    crate::commands::backup_inspect::close_inspection(state);

    let Some(done) = crate::commands::backup_triggers::take_connection_and_snapshot(
        state,
        crate::backup::SnapshotTrigger::Lock,
    ) else {
        return Ok(false);
    };

    if let LockCompletion::AwaitFileRelease = completion {
        // `recv` always returns: the worker sends on completion, and a panicking worker
        // drops the sender, which surfaces as `Err`. Either way the connection is gone.
        // In practice this returns immediately — these callers snapshot synchronously just
        // beforehand, so the `Lock` snapshot is deduplicated away.
        if done.recv().is_err() {
            warn!("The lock-time snapshot thread ended without reporting completion");
        }
    }

    Ok(true)
}

/// Locks the journal without waiting for the lock-time snapshot to finish.
pub(crate) fn lock_diary_inner(state: &DiaryState) -> Result<bool, String> {
    lock_diary_inner_with(state, LockCompletion::Detached)
}

fn emit_diary_locking(app: &AppHandle<Wry>, reason: &str) {
    if let Err(error) = app.emit("journal-locking", reason) {
        warn!("Failed to emit journal-locking event: {}", error);
    }
}

fn emit_diary_locked(app: &AppHandle<Wry>, reason: &str) {
    if let Err(error) = app.emit(
        "journal-locked",
        JournalLockedEventPayload {
            reason: reason.to_string(),
        },
    ) {
        warn!("Failed to emit journal-locked event: {}", error);
    }
}

pub(crate) fn auto_lock_diary_if_unlocked(
    state: State<DiaryState>,
    app: AppHandle<Wry>,
    reason: &str,
) -> Result<bool, String> {
    state.searches.cancel();
    emit_diary_locking(&app, reason);
    let did_lock = lock_diary_inner(&state)?;

    if did_lock {
        info!("Journal auto-locked ({})", reason);
        emit_diary_locked(&app, reason);
    }

    Ok(did_lock)
}

/// Acquires the DB lock, checks that the journal is unlocked, then calls `f` with a
/// reference to the connection.  Centralises the 4-line preamble that every command
/// that reads or writes entries would otherwise repeat.
pub(crate) fn with_unlocked_db<F, T>(state: &DiaryState, f: F) -> Result<T, String>
where
    F: FnOnce(&DatabaseConnection) -> Result<T, String>,
{
    let db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let db = db_state.as_ref().ok_or("Journal must be unlocked")?;
    f(db)
}

/// Like [`with_unlocked_db`], but only while the open connection is still the session
/// `expected` (a [`DatabaseConnection::session_id`] read earlier under this mutex);
/// otherwise returns `changed`. The check and `f` run under one guard.
///
/// For a command that releases the DB mutex for slow work (a file read, formatting) and
/// takes it again: ids it read before belong to that session. A path compare is not enough:
/// lock and re-unlock, A → B → A, and a restore that replaces the file keep the path.
pub(crate) fn with_same_session<F, T>(
    state: &DiaryState,
    expected: u64,
    changed: &str,
    f: F,
) -> Result<T, String>
where
    F: FnOnce(&DatabaseConnection) -> Result<T, String>,
{
    with_unlocked_db(state, |db| {
        if db.session_id() != expected {
            return Err(changed.to_string());
        }
        f(db)
    })
}

/// Like [`with_same_session`], with mutable access to the connection (for an operation that
/// replaces the session key, such as master-key rotation).
pub(crate) fn with_same_session_mut<F, T>(
    state: &DiaryState,
    expected: u64,
    changed: &str,
    f: F,
) -> Result<T, String>
where
    F: FnOnce(&mut DatabaseConnection) -> Result<T, String>,
{
    let mut db_state = state
        .db
        .lock()
        .map_err(|_| "Journal state lock failed".to_string())?;
    let db = db_state.as_mut().ok_or("Journal must be unlocked")?;
    if db.session_id() != expected {
        return Err(changed.to_string());
    }
    f(db)
}

mod auth_core;
mod auth_directory;
mod auth_identity;
mod auth_journals;
mod auth_policy;
mod auth_replace;
mod auth_rotate;
mod auth_slots;

pub use auth_core::*;
pub use auth_directory::*;
pub use auth_identity::*;
pub use auth_journals::*;
pub use auth_policy::*;
pub use auth_replace::*;
pub use auth_rotate::*;
pub use auth_slots::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::create_database;

    #[test]
    fn test_with_unlocked_db_locked_returns_error() {
        let (_fixture, state, _, _) = test_helpers::make_state("wudb_locked");
        let err = with_unlocked_db(&state, |_db| Ok(())).unwrap_err();
        assert!(err.contains("Journal must be unlocked"), "got: {}", err);
    }

    #[test]
    fn test_with_unlocked_db_unlocked_returns_inner_result() {
        let (_fixture, state, db_path, _) = test_helpers::make_state("wudb_unlocked");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        *state.db.lock().unwrap() = Some(db);
        let result: Result<i32, String> = with_unlocked_db(&state, |_db| Ok(42));
        assert_eq!(result.unwrap(), 42);
    }

    #[test]
    fn test_lock_diary_locks_even_when_a_path_mutex_is_poisoned() {
        let (_fixture, state, db_path, _backups) = test_helpers::make_state("lock_poisoned_path");
        let db = create_database(&db_path, "test".to_string()).unwrap();
        *state.db.lock().unwrap() = Some(db);

        let result = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = state.paths.lock().unwrap();
                    panic!("deliberately poisoning this mutex for a test");
                })
                .join()
        });
        assert!(result.is_err());

        assert!(lock_diary_inner(&state).unwrap());
        assert!(
            state.db.lock().unwrap().is_none(),
            "a poisoned path mutex must not leave the journal unlocked"
        );
    }
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;

    pub struct TestFixture {
        _temp_dir: tempfile::TempDir,
    }

    impl TestFixture {
        pub fn path(&self) -> &std::path::Path {
            self._temp_dir.path()
        }
    }

    pub fn make_state(name: &str) -> (TestFixture, DiaryState, PathBuf, PathBuf) {
        let temp_dir = tempfile::Builder::new()
            .prefix(&format!("mini-diarium-auth-{name}-"))
            .tempdir()
            .unwrap();
        let db_path = temp_dir.path().join("diary.db");
        let backups_dir = temp_dir.path().join("backups");
        let app_data_dir = temp_dir.path().join("app-data");
        let state = DiaryState::new(db_path.clone(), backups_dir.clone(), app_data_dir.clone());
        let fixture = TestFixture {
            _temp_dir: temp_dir,
        };
        (fixture, state, db_path, backups_dir)
    }

    /// Spawns a thread that holds `state.backup_ops`, then runs `probe` **on its own thread**
    /// and proves it genuinely blocks on the same lock — not just "happened to finish after
    /// some flag got set", which is true of *any* slow-enough probe regardless of whether it
    /// touches `backup_ops` at all (an earlier version of this helper made exactly that
    /// mistake: `create_backup_now_inner`'s own I/O routinely takes longer than a 50ms
    /// window, so the assertion passed even with the lock acquisition deleted).
    ///
    /// The structural proof is two-sided: while the holder still has `backup_ops`, `probe`
    /// must **not** have completed within a generous window (a probe that skips the lock
    /// completes almost immediately, well inside it); once the holder releases, `probe` must
    /// complete promptly. Only a probe that actually blocks on `backup_ops` satisfies both.
    ///
    /// Shared by `commands::backup`'s own tests (the four IPC commands) and
    /// `commands::backup_triggers`'s tests (Task F3: the trigger paths) — both need the exact
    /// same structural proof against the exact same lock.
    pub fn assert_serializes_on_backup_ops(state: &DiaryState, probe: impl FnOnce() + Send) {
        let (holder_ready_tx, holder_ready_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (probe_done_tx, probe_done_rx) = std::sync::mpsc::channel::<()>();

        std::thread::scope(|scope| {
            scope.spawn(move || {
                let guard = state.backup_ops.lock().unwrap();
                holder_ready_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                drop(guard);
            });

            holder_ready_rx
                .recv()
                .expect("the backup_ops holder thread must signal acquisition");

            scope.spawn(move || {
                probe();
                let _ = probe_done_tx.send(());
            });

            let completed_while_locked =
                probe_done_rx.recv_timeout(std::time::Duration::from_millis(300));

            // Release the holder *before* asserting: `thread::scope` joins every spawned
            // thread before returning, including on a panic unwinding through this block, so
            // asserting first (and panicking on a regression) would leave the holder thread
            // blocked on `release_rx.recv()` forever with nothing left to send it — hanging
            // the test instead of failing it.
            release_tx
                .send(())
                .expect("the backup_ops holder thread must still be waiting to release");

            assert!(
                completed_while_locked.is_err(),
                "the probe completed while a concurrent thread still held backup_ops — it did \
                 not actually wait for the lock"
            );

            probe_done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect(
                    "the probe did not complete even after the backup_ops holder released the \
                     lock",
                );
        });
    }
}
