use crate::db::DatabaseConnection;
use log::{info, warn};
#[cfg(any(target_os = "windows", target_os = "macos", test))]
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, MutexGuard,
};
#[cfg(any(target_os = "windows", target_os = "macos", test))]
use std::sync::{mpsc, PoisonError};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::time::Duration;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
use std::time::Instant;
use tauri::{AppHandle, Emitter, State, Wry};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use tauri::{Listener, Manager};

/// Upper bound the backend waits for the frontend to flush pending edits before an OS
/// session lock, logoff, or suspend event closes the journal (TODO-0170).
#[cfg(any(target_os = "windows", target_os = "macos"))]
const OS_LOCK_FLUSH_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JournalPaths {
    pub journal_id: Option<String>,
    pub journal_key: String,
    pub db_path: PathBuf,
    /// The default store beside the journal. When `external` is set, new user backups do not
    /// go here.
    pub user_backups: PathBuf,
    /// The store in the folder that the user selected.
    pub external: Option<crate::backup::ExternalStore>,
    pub safety_backups: PathBuf,
}

impl JournalPaths {
    pub(crate) fn from_journal(
        app: &Path,
        journal: &crate::config::JournalConfig,
    ) -> Result<Self, String> {
        let (db_path, user_backups) = crate::config::registered_paths(journal)?;
        let journal_key = crate::backup::journal_key(Some(&journal.id))?;
        let safety_backups = app.join("safety").join(&journal_key);
        let external = crate::config::external_store(app, journal);
        Ok(Self {
            journal_id: Some(journal.id.clone()),
            journal_key,
            db_path,
            user_backups,
            external,
            safety_backups,
        })
    }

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
        let external = match journal_id.as_deref() {
            Some(id) => {
                // Propagate config read errors rather than falling back to None, which would
                // silently drop the user's selected external backup store.
                let journals = crate::config::strict_journals(app)?;
                journals
                    .iter()
                    .find(|j| j.id == id)
                    .and_then(|journal| crate::config::external_store(app, journal))
            }
            None => None,
        };
        Ok(Self {
            journal_id,
            journal_key,
            db_path,
            user_backups,
            external,
            safety_backups,
        })
    }

    pub(crate) fn user_location(&self) -> crate::backup::external::BackupLocation {
        use crate::backup::external::BackupLocation;
        match &self.external {
            Some(store) => BackupLocation::External(store.clone()),
            None => BackupLocation::Default(self.user_backups.clone()),
        }
    }

    /// The record of the last failed backup in the default folder. `None` for a journal without a
    /// registration, and for a selected folder, whose catalog has its own record.
    pub(crate) fn failure_record(&self, app: &Path) -> Option<crate::backup::FailureRecord> {
        if self.external.is_some() {
            return None;
        }
        let id = self.journal_id.as_deref()?;
        crate::backup::FailureRecord::new(app, id, &self.user_backups).ok()
    }

    /// Where and how to take a user backup of this journal.
    pub(crate) fn user_target(&self, app: &Path) -> super::backup_triggers::UserTarget {
        super::backup_triggers::UserTarget {
            db_path: self.db_path.clone(),
            location: self.user_location(),
            failures: self.failure_record(app),
        }
    }
}

/// Shared state for the database connection.
///
/// # Cross-Crate Lock Ordering
/// Global lock acquisition order across `src-tauri` and `mini-diarium-core`:
/// `jobs` -> `backup_ops` -> `db` -> `paths`
/// Core's per-directory `config.json` lock (`config::config_lock`) is a leaf lock and never
/// calls back into any `DiaryState` lock.
pub struct DiaryState {
    pub(crate) searches: super::search::SearchGeneration,
    pub(crate) jobs: super::jobs::Jobs,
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
    /// Copy workers and time-limited operations for backup folders that the user selected.
    pub(crate) external: super::external_backups::ExternalBackups,
    /// A checked backup file that waits for the name and folder of the new journal.
    pub(crate) recovery: Mutex<Option<super::journal_recovery::OpenRecovery>>,
    /// Monotonic counter bumped on every `publish()` of `paths` so concurrent create/unlock
    /// operations cannot install a connection for a stale journal selection.
    selection_gen: std::sync::atomic::AtomicU64,
    /// Active count of journal-selection transitions (`switch_journal`, etc.) spanning
    /// auto-lock through `publish()`, so `install_opened_connection` never races a switch
    /// without blocking unlocks during non-switching operations like backup restore.
    selection_in_progress: std::sync::atomic::AtomicUsize,
    /// On-disk [`crate::fs_publish::FileIdentity`] captured when the current session opened its
    /// database, keyed by `session_id`, so destructive operations fail closed if the file at
    /// `db_path` was replaced before confirmation or execution.
    opened_file_id: Mutex<Option<(u64, crate::fs_publish::FileIdentity)>>,
}

pub(crate) struct SelectionTransitionGuard<'a> {
    counter: &'a std::sync::atomic::AtomicUsize,
}

impl Drop for SelectionTransitionGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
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
    pub(crate) fn begin_selection_transition(&self) -> SelectionTransitionGuard<'_> {
        self.selection_in_progress.fetch_add(1, Ordering::AcqRel);
        SelectionTransitionGuard {
            counter: &self.selection_in_progress,
        }
    }
    pub(crate) fn paths_with_gen(&self) -> Result<(JournalPaths, u64, u64), String> {
        if self.selection_in_progress.load(Ordering::Acquire) > 0 {
            return Err("Journal selection changed".to_string());
        }
        let p = self
            .paths
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        let gen = self.selection_gen.load(Ordering::Acquire);
        Ok((p.clone(), gen, gen))
    }
    pub(crate) fn publish(&self, paths: JournalPaths) -> Result<(), String> {
        let mut guard = self
            .paths
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        *guard = paths;
        self.selection_gen.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    /// Publishes `paths` only if `selection_gen` still equals `expected_gen` and no selection
    /// transition is active, preventing recovery from overwriting a concurrent journal switch.
    pub(crate) fn publish_if_generation(
        &self,
        expected_gen: u64,
        paths: JournalPaths,
    ) -> Result<bool, String> {
        let mut guard = self
            .paths
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        if self.selection_in_progress.load(Ordering::Acquire) > 0
            || self.selection_gen.load(Ordering::Acquire) != expected_gen
        {
            return Ok(false);
        }
        *guard = paths;
        self.selection_gen.fetch_add(1, Ordering::AcqRel);
        Ok(true)
    }
    pub(crate) fn opened_file_id_for_session(
        &self,
        session_id: u64,
    ) -> Option<crate::fs_publish::FileIdentity> {
        let guard = self.opened_file_id.lock().ok()?;
        match *guard {
            Some((sid, id)) if sid == session_id => Some(id),
            _ => None,
        }
    }
    /// Atomically validates transition stability, selection generation, path equality, and
    /// on-disk file identity while holding BOTH `db` and `paths` (respecting `db -> paths`
    /// lock order) so `publish()` can never interleave and leave a mismatched connection/path
    /// pair.
    pub(crate) fn install_opened_connection(
        &self,
        db_conn: DatabaseConnection,
        db_path: &Path,
        expected_selection_gen: u64,
        expected_transitions: u64,
        pre_open_file_id: Option<crate::fs_publish::FileIdentity>,
    ) -> Result<(), String> {
        let mut db_state = self
            .db
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        let paths_guard = self
            .paths
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        if self.selection_in_progress.load(Ordering::Acquire) > 0
            || self.selection_gen.load(Ordering::Acquire) != expected_selection_gen
            || paths_guard.db_path != db_path
        {
            return Err("Journal selection changed".to_string());
        }
        let _ = expected_transitions;
        let current_file_id = crate::fs_publish::file_identity(db_path)
            .map_err(|e| format!("Failed to verify journal file identity: {e}"))?;
        if let Some(pre_id) = pre_open_file_id {
            if pre_id != current_file_id {
                return Err("Journal selection changed".to_string());
            }
        }
        let sid = db_conn.session_id();
        *db_state = Some(db_conn);
        if let Ok(mut guard) = self.opened_file_id.lock() {
            *guard = Some((sid, current_file_id));
        }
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
            jobs: Default::default(),
            db: Mutex::new(None),
            paths: Mutex::new(
                JournalPaths::build(&app_data_dir, db_path, backups_dir, None)
                    .expect("Unregistered key is constant"),
            ),
            inspection: Mutex::new(None),
            backup_ops: Arc::new(Mutex::new(())),
            external: super::external_backups::ExternalBackups::new(app_data_dir.clone()),
            recovery: Mutex::new(None),
            selection_gen: std::sync::atomic::AtomicU64::new(0),
            selection_in_progress: std::sync::atomic::AtomicUsize::new(0),
            opened_file_id: Mutex::new(None),
            app_data_dir,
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

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[derive(Clone, serde::Serialize)]
struct JournalLockingEventPayload {
    reason: String,
    id: String,
    session: String,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[derive(Clone, serde::Serialize)]
struct JournalLockingCancelledPayload {
    id: String,
}

#[derive(Clone, serde::Serialize)]
struct JournalLockedEventPayload {
    reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    save_unconfirmed: Option<bool>,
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
    lock_diary_inner_for_session(state, None, completion, None)
}

/// Captures the confirmed unlocked journal registration, session ID, and on-disk file
/// identity before a destructive or relocating transition (`reset_diary`, `change_diary_directory`).
#[derive(Clone, Debug)]
pub(crate) struct ConfirmedJournalTarget {
    pub paths: JournalPaths,
    pub session_id: u64,
    pub file_id: crate::fs_publish::FileIdentity,
}

/// Parses a canonical non-zero decimal editor session string.
pub(crate) fn parse_confirmed_session(session: &str) -> Result<u64, String> {
    if session.is_empty()
        || session.starts_with('0')
        || !session.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("Journal selection changed".to_string());
    }
    session
        .parse::<u64>()
        .ok()
        .filter(|&id| id > 0)
        .ok_or_else(|| "Journal selection changed".to_string())
}

/// Validates that the currently selected, unlocked journal matches the confirmed identity
/// captured by the UI before any confirmation or file dialog opened.
pub(crate) fn validate_confirmed_unlocked_target(
    state: &DiaryState,
    expected_session: u64,
    expected_journal_id: Option<&str>,
    expected_db_path: Option<&str>,
) -> Result<ConfirmedJournalTarget, String> {
    let paths = state.paths()?;
    if let Some(id) = expected_journal_id {
        if paths.journal_id.as_deref() != Some(id) {
            return Err("Journal selection changed".to_string());
        }
    }
    if let Some(db_path) = expected_db_path {
        if paths.db_path != Path::new(db_path) {
            return Err("Journal selection changed".to_string());
        }
    }
    let open_id = {
        let db = state
            .db
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        db.as_ref()
            .map(DatabaseConnection::session_id)
            .ok_or_else(|| "Journal must be unlocked".to_string())?
    };
    if open_id != expected_session {
        return Err("Journal selection changed".to_string());
    }
    let current_file_id = crate::fs_publish::file_identity(&paths.db_path)
        .map_err(|_| "Journal file identity could not be verified".to_string())?;
    if let Some(opened_id) = state.opened_file_id_for_session(open_id) {
        if opened_id != current_file_id {
            return Err("Journal selection changed".to_string());
        }
    }
    Ok(ConfirmedJournalTarget {
        paths,
        session_id: expected_session,
        file_id: current_file_id,
    })
}

/// Snapshots (best-effort), closes the confirmed session awaiting file release, and
/// reacquires `backup_ops` while revalidating registration, locked state, and on-disk
/// file identity.
///
/// Releases `backup_ops` before awaiting lock-time file release so the detached lock-time
/// snapshot thread can acquire `backup_ops` without deadlocking. Shared by Reset and Move.
pub(crate) fn lock_and_revalidate_target<'a>(
    state: &'a DiaryState,
    target: &ConfirmedJournalTarget,
    trigger_label: &'static str,
    before_snapshot: impl FnOnce(),
    after_close: impl FnOnce(),
) -> Result<(bool, MutexGuard<'a, ()>), (bool, String)> {
    // 1. Pre-check under backup_ops, then drop before snapshot_before_destructive (no recursive lock).
    {
        let _ops = state
            .backup_ops
            .lock()
            .map_err(|_| (false, "Journal state lock failed".to_string()))?;
        if state.paths().map_err(|e| (false, e))? != target.paths {
            return Err((false, "Journal selection changed".to_string()));
        }
        let open_id = state
            .db
            .lock()
            .map_err(|_| (false, "Journal state lock failed".to_string()))?
            .as_ref()
            .map(DatabaseConnection::session_id);
        if open_id != Some(target.session_id) {
            return Err((false, "Journal selection changed".to_string()));
        }
    }

    before_snapshot();

    // 2. Best-effort pre-destructive safety snapshot (preserves documented snapshot-failure policy).
    crate::commands::backup_triggers::snapshot_before_destructive(state, trigger_label);

    // 3. Close ONLY the confirmed session, awaiting file release WITHOUT holding `backup_ops`.
    let did_lock = lock_diary_inner_for_session(
        state,
        Some(target.session_id),
        LockCompletion::AwaitFileRelease,
        None,
    )
    .map_err(|e| (false, e))?;

    after_close();

    // 4. Reacquire `backup_ops` and revalidate registration, locked state, and file identity.
    let ops = state
        .backup_ops
        .lock()
        .map_err(|_| (did_lock, "Journal state lock failed".to_string()))?;
    if !did_lock {
        return Err((false, "Journal selection changed".to_string()));
    }
    if state.paths().map_err(|e| (did_lock, e))? != target.paths {
        return Err((did_lock, "Journal selection changed".to_string()));
    }
    {
        let db = state
            .db
            .lock()
            .map_err(|_| (did_lock, "Journal state lock failed".to_string()))?;
        if db.is_some() {
            return Err((did_lock, "Journal selection changed".to_string()));
        }
    }
    match crate::fs_publish::file_identity(&target.paths.db_path) {
        Ok(actual_id) if actual_id == target.file_id => {}
        _ => return Err((did_lock, "Journal selection changed".to_string())),
    }
    Ok((did_lock, ops))
}

/// Session-aware variant of [`lock_diary_inner_with`]. When `expected_session` is `Some(id)`,
/// closes the journal and any open inspection only if the currently open connection matches
/// `id`, so a delayed OS lock can never close a newer session.
fn lock_diary_inner_for_session(
    state: &DiaryState,
    expected_session: Option<u64>,
    completion: LockCompletion,
    connection_taken: Option<&AtomicBool>,
) -> Result<bool, String> {
    // A lock for one session must not cancel a job of a newer session. Its caller,
    // `auto_lock_after_flush_core`, holds these guards already.
    let _no_jobs = expected_session.is_none().then(|| state.jobs.close());
    let _no_searches = expected_session.is_none().then(|| state.searches.close());
    if expected_session.is_none() {
        // First, and unconditionally: a snapshot opened for inspection holds a decrypted database
        // and a master key of its own, and locking the journal while that stays open would leave
        // the app's content readable behind a locked screen. This runs before the early return
        // below, so it covers the already-locked case a journal switch produces.
        crate::commands::backup_inspect::close_inspection(state);
    }

    let Some(done) = crate::commands::backup_triggers::take_connection_and_snapshot_if_session(
        state,
        crate::backup::SnapshotTrigger::Lock,
        expected_session,
        connection_taken,
    ) else {
        return Ok(false);
    };

    // Also after an early close above: an open that already passed its unlocked check holds
    // `backup_ops` and can install its snapshot until the connection is taken.
    crate::commands::backup_inspect::close_inspection(state);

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
    emit_diary_locked_with(app, reason, None, None);
}

fn emit_diary_locked_with(
    app: &AppHandle<Wry>,
    reason: &str,
    session: Option<u64>,
    save_unconfirmed: Option<bool>,
) {
    if let Err(error) = app.emit(
        "journal-locked",
        JournalLockedEventPayload {
            reason: reason.to_string(),
            session: session.map(|id| id.to_string()),
            save_unconfirmed,
        },
    ) {
        warn!("Failed to emit journal-locked event: {}", error);
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn emit_diary_locking_cancelled(app: &AppHandle<Wry>, id: u64) {
    if let Err(error) = app.emit(
        "journal-locking-cancelled",
        JournalLockingCancelledPayload { id: id.to_string() },
    ) {
        warn!("Failed to emit journal-locking-cancelled event: {}", error);
    }
}

/// Outcome of one OS-triggered flush-then-lock attempt.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OsLockOutcome {
    /// No journal was open when the attempt started; no `journal-locking` event was emitted.
    AlreadyLocked,
    /// The observed session was locked by this attempt.
    Locked { session: u64, flush_confirmed: bool },
    /// The observed session was already locked or replaced before this attempt took it.
    SessionChanged,
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
struct UnlistenGuard<L, U: FnOnce(L)> {
    listener: Option<L>,
    unlisten: Option<U>,
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
impl<L, U: FnOnce(L)> Drop for UnlistenGuard<L, U> {
    fn drop(&mut self) {
        if let (Some(listener), Some(unlisten)) = (self.listener.take(), self.unlisten.take()) {
            unlisten(listener);
        }
    }
}

/// Registers a one-shot acknowledgement listener before emitting the flush request, waits up
/// to `deadline` on a real `mpsc::channel`, and always unregisters the listener on exit
/// (including on panic).
#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn wait_for_flush_ack<L, R, E, U>(
    deadline: Instant,
    register_listener: R,
    emit_request: E,
    unlisten: U,
) -> bool
where
    R: FnOnce(Box<dyn FnOnce(bool) + Send>) -> L,
    E: FnOnce() -> bool,
    U: FnOnce(L),
{
    let (tx, rx) = mpsc::channel::<bool>();
    let listener = register_listener(Box::new(move |confirmed| {
        let _ = tx.send(confirmed);
    }));
    let _unlisten_guard = UnlistenGuard {
        listener: Some(listener),
        unlisten: Some(unlisten),
    };
    if emit_request() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            false
        } else {
            rx.recv_timeout(remaining) == Ok(true)
        }
    } else {
        false
    }
}

/// Keeps an OS-lock attempt fail-closed through both the flush wait and the lock handoff:
/// if either panics or returns an error before `finish` is called, `Drop` still locks
/// `target_session` (or honors `connection_taken` if the DB was already removed before a
/// panic), closes inspection, and delivers the terminal notification so the frontend freeze
/// cannot strand.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
struct FailClosedLockGuard<'a, N>
where
    N: FnOnce(OsLockOutcome),
{
    state: &'a DiaryState,
    target_session: u64,
    connection_taken: &'a AtomicBool,
    on_terminal: Option<N>,
    armed: bool,
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
impl<'a, N> FailClosedLockGuard<'a, N>
where
    N: FnOnce(OsLockOutcome),
{
    fn new(
        state: &'a DiaryState,
        target_session: u64,
        connection_taken: &'a AtomicBool,
        on_terminal: N,
    ) -> Self {
        Self {
            state,
            target_session,
            connection_taken,
            on_terminal: Some(on_terminal),
            armed: true,
        }
    }

    fn finish(mut self, outcome: OsLockOutcome) -> OsLockOutcome {
        self.armed = false;
        if let Some(notify) = self.on_terminal.take() {
            notify(outcome);
        }
        outcome
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
impl<N> Drop for FailClosedLockGuard<'_, N>
where
    N: FnOnce(OsLockOutcome),
{
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let already_taken = self.connection_taken.load(Ordering::Acquire);
        let did_lock = if already_taken {
            crate::commands::backup_inspect::close_inspection(self.state);
            true
        } else {
            lock_diary_inner_for_session(
                self.state,
                Some(self.target_session),
                LockCompletion::Detached,
                None,
            )
            .unwrap_or(false)
        };
        let outcome = if did_lock {
            OsLockOutcome::Locked {
                session: self.target_session,
                flush_confirmed: false,
            }
        } else {
            OsLockOutcome::SessionChanged
        };
        if let Some(notify) = self.on_terminal.take() {
            notify(outcome);
        }
    }
}

/// Testable core of the OS-event flush-before-lock handshake (TODO-0170).
#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn auto_lock_after_flush_core<F, L, N>(
    state: &DiaryState,
    deadline: Instant,
    request_flush: F,
    lock_session: L,
    on_terminal: N,
) -> Result<OsLockOutcome, String>
where
    F: FnOnce(u64, Instant) -> bool,
    L: FnOnce(&DiaryState, u64, &AtomicBool) -> Result<bool, String>,
    N: FnOnce(OsLockOutcome),
{
    // Close both job and search admission BEFORE the first `db` acquisition so an active
    // search scan is cancelled immediately and cannot consume the OS flush window waiting
    // behind its own database guard. Both guards stay held through flush and session removal.
    let _no_jobs = state.jobs.close();
    let _no_searches = state.searches.close();
    let target_session = state
        .db
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|db| db.session_id());

    let Some(target_session) = target_session else {
        // Close any pre-auth inspected snapshot without touching `state.db`, so a concurrent
        // unlock cannot be disturbed while returning `AlreadyLocked`.
        crate::commands::backup_inspect::close_inspection(state);
        return Ok(OsLockOutcome::AlreadyLocked);
    };

    let connection_taken = AtomicBool::new(false);
    let guard = FailClosedLockGuard::new(state, target_session, &connection_taken, on_terminal);
    let flush_confirmed = request_flush(target_session, deadline);
    let did_lock = lock_session(state, target_session, &connection_taken)?;
    let outcome = if did_lock {
        OsLockOutcome::Locked {
            session: target_session,
            flush_confirmed,
        }
    } else {
        OsLockOutcome::SessionChanged
    };
    Ok(guard.finish(outcome))
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn dispatch_os_lock_outcome<L, C>(
    outcome: OsLockOutcome,
    reason: &'static str,
    id: u64,
    emit_locked: L,
    emit_cancelled: C,
) where
    L: FnOnce(&'static str, u64, Option<bool>),
    C: FnOnce(u64),
{
    match outcome {
        OsLockOutcome::AlreadyLocked => {}
        OsLockOutcome::Locked {
            session,
            flush_confirmed,
        } => {
            if flush_confirmed {
                info!("Journal auto-locked due to {}", reason);
            } else {
                warn!(
                    "Journal auto-locked due to {} without frontend save confirmation",
                    reason
                );
            }
            emit_locked(reason, session, (!flush_confirmed).then_some(true));
        }
        OsLockOutcome::SessionChanged => {
            emit_cancelled(id);
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn run_os_lock_worker_loop<F>(rx: mpsc::Receiver<(&'static str, Instant)>, mut handle: F)
where
    F: FnMut(u64, &'static str, Instant),
{
    for (id, (reason, deadline)) in (1_u64..).zip(rx) {
        if std::panic::catch_unwind(AssertUnwindSafe(|| {
            handle(id, reason, deadline);
        }))
        .is_err()
        {
            warn!("OS auto-lock worker recovered from an unexpected panic");
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn run_os_auto_lock_once(app: &AppHandle<Wry>, id: u64, reason: &'static str, deadline: Instant) {
    let state = app.state::<DiaryState>();
    let ack_event = format!("journal-locking-ack-{id}");
    let result = auto_lock_after_flush_core(
        &state,
        deadline,
        |session, deadline| {
            wait_for_flush_ack(
                deadline,
                |notify| {
                    app.once(&ack_event, move |event| {
                        notify(event.payload() == "true");
                    })
                },
                || {
                    let payload = JournalLockingEventPayload {
                        reason: reason.to_string(),
                        id: id.to_string(),
                        session: session.to_string(),
                    };
                    app.emit("journal-locking", payload)
                        .map_err(|error| warn!("Failed to emit journal-locking event: {}", error))
                        .is_ok()
                },
                |listener| app.unlisten(listener),
            )
        },
        |state, session, taken| {
            lock_diary_inner_for_session(
                state,
                Some(session),
                LockCompletion::Detached,
                Some(taken),
            )
        },
        |outcome| {
            dispatch_os_lock_outcome(
                outcome,
                reason,
                id,
                |r, s, u| emit_diary_locked_with(app, r, Some(s), u),
                |req_id| emit_diary_locking_cancelled(app, req_id),
            );
        },
    );

    if let Err(error) = result {
        warn!("Failed to auto-lock journal ({}): {}", reason, error);
    }
}

/// Pre-started background worker for OS session lock/logoff/suspend events (TODO-0170).
///
/// Starting the thread during `screen_lock::init` keeps the Win32 `WndProc` and macOS
/// `mainQueue` callbacks completely non-blocking: triggering an OS lock only computes the
/// absolute deadline and sends `(reason, deadline)` on an `mpsc` channel.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) struct OsAutoLockWorker {
    tx: mpsc::Sender<(&'static str, Instant)>,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl OsAutoLockWorker {
    pub(crate) fn start(app: AppHandle<Wry>) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<(&'static str, Instant)>();
        std::thread::Builder::new()
            .name("os-auto-lock".to_string())
            .spawn(move || {
                run_os_lock_worker_loop(rx, |id, reason, deadline| {
                    run_os_auto_lock_once(&app, id, reason, deadline);
                });
            })
            .map_err(|e| format!("Failed to start OS auto-lock worker: {e}"))?;
        Ok(Self { tx })
    }

    pub(crate) fn trigger(&self, reason: &'static str) {
        let deadline = Instant::now() + OS_LOCK_FLUSH_TIMEOUT;
        if self.tx.send((reason, deadline)).is_err() {
            warn!("OS auto-lock worker channel closed before handling {reason}");
        }
    }
}

pub(crate) fn auto_lock_diary_if_unlocked(
    state: State<DiaryState>,
    app: AppHandle<Wry>,
    reason: &str,
) -> Result<bool, String> {
    let _no_jobs = state.jobs.close();
    state.searches.cancel();
    emit_diary_locking(&app, reason);
    let did_lock = lock_diary_inner(&state)?;

    if did_lock {
        info!("Journal auto-locked ({})", reason);
        emit_diary_locked(&app, reason);
    }

    Ok(did_lock)
}

/// Access to the journal, optionally only to the one that was open at an earlier moment.
#[derive(Clone, Copy)]
pub(crate) struct JournalRef<'a> {
    state: &'a DiaryState,
    /// [`super::jobs::Jobs::transitions`] at that moment. The outer `None` accepts any journal.
    called: Option<Option<u64>>,
}

impl<'a> From<&'a DiaryState> for JournalRef<'a> {
    fn from(state: &'a DiaryState) -> Self {
        Self {
            state,
            called: None,
        }
    }
}

impl std::ops::Deref for JournalRef<'_> {
    type Target = DiaryState;
    fn deref(&self) -> &DiaryState {
        self.state
    }
}

impl<'a> JournalRef<'a> {
    pub(crate) fn called_at(state: &'a DiaryState, transitions: Option<u64>) -> Self {
        Self {
            state,
            called: Some(transitions),
        }
    }

    /// Every path that takes the journal away counts itself before it waits for `db`, so an
    /// equal number under this guard means that the journal is still the same.
    pub(crate) fn lock_db(self) -> Result<MutexGuard<'a, Option<DatabaseConnection>>, String> {
        let guard = self
            .state
            .db
            .lock()
            .map_err(|_| "Journal state lock failed".to_string())?;
        match self.called {
            Some(called) if called.is_none() || called != self.state.jobs.transitions() => {
                Err("Journal session changed".to_string())
            }
            _ => Ok(guard),
        }
    }
}

/// Acquires the DB lock, checks that the journal is unlocked, then calls `f` with a
/// reference to the connection.  Centralises the 4-line preamble that every command
/// that reads or writes entries would otherwise repeat.
pub(crate) fn with_unlocked_db<'a, F, T>(
    journal: impl Into<JournalRef<'a>>,
    f: F,
) -> Result<T, String>
where
    F: FnOnce(&DatabaseConnection) -> Result<T, String>,
{
    let db_state = journal.into().lock_db()?;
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
    use std::time::Duration;
    use test_helpers::make_state;

    #[test]
    fn an_os_lock_cancels_the_job_before_it_reads_the_session() {
        let (_fixture, state, db_path, _) = test_helpers::make_state("os_lock_job");
        *state.db.lock().unwrap() = Some(create_database(&db_path, "test".to_string()).unwrap());
        let outcome = crate::commands::jobs::tests::assert_cancels_job(&state, |state| {
            auto_lock_after_flush_core(
                state,
                Instant::now() + Duration::from_secs(1),
                |_, _| true,
                |state, session, taken| {
                    lock_diary_inner_for_session(
                        state,
                        Some(session),
                        LockCompletion::Detached,
                        Some(taken),
                    )
                },
                |_| {},
            )
        });
        assert!(matches!(outcome.unwrap(), OsLockOutcome::Locked { .. }));
        assert!(state.db.lock().unwrap().is_none());
    }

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

    // ─── OS-lock flush handshake tests (TODO-0170) ───────────────────────────

    #[test]
    fn test_wait_for_flush_ack_succeeds_and_unlistens() {
        let mut unlistened = None;
        let confirmed = wait_for_flush_ack(
            Instant::now() + Duration::from_secs(1),
            |notify| {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(10));
                    notify(true);
                });
                42u64
            },
            || true,
            |id| unlistened = Some(id),
        );
        assert!(confirmed);
        assert_eq!(unlistened, Some(42));
    }

    #[test]
    fn test_wait_for_flush_ack_negative_ack_returns_immediately() {
        let start = Instant::now();
        let mut unlistened = false;
        let confirmed = wait_for_flush_ack(
            start + Duration::from_secs(5),
            |notify| {
                std::thread::spawn(move || notify(false));
            },
            || true,
            |()| unlistened = true,
        );
        assert!(!confirmed);
        assert!(unlistened);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "negative ack must wake immediately without waiting for the full deadline"
        );
    }

    #[test]
    fn test_wait_for_flush_ack_times_out_and_unlistens() {
        let start = Instant::now();
        let mut unlistened = false;
        let _held_notify = std::sync::Arc::new(Mutex::new(None));
        let holder = Arc::clone(&_held_notify);

        let confirmed = wait_for_flush_ack(
            start + Duration::from_millis(45),
            move |notify| {
                *holder.lock().unwrap() = Some(notify);
            },
            || true,
            |()| unlistened = true,
        );
        let elapsed = start.elapsed();
        assert!(!confirmed);
        assert!(unlistened);
        assert!(
            elapsed >= Duration::from_millis(35),
            "expected timeout wait, elapsed={elapsed:?}"
        );
    }

    #[test]
    fn test_wait_for_flush_ack_skips_wait_on_emit_failure() {
        let start = Instant::now();
        let mut unlistened = false;
        let _held = Arc::new(Mutex::new(None));
        let holder = Arc::clone(&_held);

        let confirmed = wait_for_flush_ack(
            start + Duration::from_secs(5),
            move |notify| {
                *holder.lock().unwrap() = Some(notify);
            },
            || false,
            |()| unlistened = true,
        );
        assert!(!confirmed);
        assert!(unlistened);
        assert!(start.elapsed() < Duration::from_millis(250));
    }

    #[test]
    fn test_wait_for_flush_ack_handles_disconnected_channel() {
        let start = Instant::now();
        let mut unlistened = false;
        let confirmed = wait_for_flush_ack(
            start + Duration::from_secs(5),
            |notify| {
                // Dropping `notify` disconnects the channel immediately.
                drop(notify);
            },
            || true,
            |()| unlistened = true,
        );
        assert!(!confirmed);
        assert!(unlistened);
        assert!(start.elapsed() < Duration::from_millis(250));
    }

    #[test]
    fn test_wait_for_flush_ack_ignores_late_ack_and_allows_next_attempt() {
        type AckCallback = Box<dyn FnOnce(bool) + Send>;
        let late_slot: Arc<Mutex<Option<AckCallback>>> = Arc::new(Mutex::new(None));
        let slot_clone = Arc::clone(&late_slot);

        let first = wait_for_flush_ack(
            Instant::now() + Duration::from_millis(25),
            move |notify| {
                *slot_clone.lock().unwrap() = Some(notify);
            },
            || true,
            |()| {},
        );
        assert!(!first);

        // Fire the late ack from attempt 1 after it timed out; it must not panic or affect attempt 2.
        if let Some(late_notify) = late_slot.lock().unwrap().take() {
            late_notify(true);
        }

        let second = wait_for_flush_ack(
            Instant::now() + Duration::from_secs(1),
            |notify| {
                notify(true);
            },
            || true,
            |()| {},
        );
        assert!(second);
    }

    #[test]
    fn test_os_lock_waits_for_flush_and_preserves_saved_edit() {
        use crate::commands::entries::{save_entry_inner, EditorSession};
        use crate::db::{get_entry_by_id, insert_entry, open_database, DiaryEntry};

        let (_fixture, state, db_path, backups_dir) = make_state("os_lock_saves_edit");
        let db = create_database(&db_path, "secret".to_string()).unwrap();
        let session_id = db.session_id();
        let entry_id = insert_entry(
            &db,
            &DiaryEntry {
                id: 0,
                date: "2026-12-18".to_string(),
                title: "Before lock".to_string(),
                text: "<p>Original text</p>".to_string(),
                word_count: 2,
                date_created: "2026-12-18T00:00:00Z".to_string(),
                date_updated: "2026-12-18T00:00:00Z".to_string(),
                metadata: None,
                locked: false,
            },
        )
        .unwrap();
        *state.db.lock().unwrap() = Some(db);

        let mut terminal = None;
        let outcome = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_secs(1),
            |observed_session, _deadline| {
                assert_eq!(observed_session, session_id);
                let editor_session = EditorSession::try_from(observed_session.to_string()).unwrap();
                let save_outcome = save_entry_inner(
                    entry_id,
                    "Saved before OS lock",
                    "<p>Continuous typing preserved</p>",
                    None,
                    editor_session,
                    &state,
                )
                .expect("journal must still be open during OS-lock flush");
                assert_eq!(save_outcome, crate::db::SaveOutcome::Saved);
                true
            },
            |state, session, taken| {
                lock_diary_inner_for_session(
                    state,
                    Some(session),
                    LockCompletion::AwaitFileRelease,
                    Some(taken),
                )
            },
            |outcome| terminal = Some(outcome),
        )
        .unwrap();

        assert_eq!(
            outcome,
            OsLockOutcome::Locked {
                session: session_id,
                flush_confirmed: true
            }
        );
        assert_eq!(terminal, Some(outcome));
        assert!(state.db.lock().unwrap().is_none());

        // Reopen the encrypted database from disk to verify the edit survived.
        let reopened = open_database(&db_path, "secret".to_string(), &backups_dir).unwrap();
        let persisted = get_entry_by_id(&reopened, entry_id).unwrap().unwrap();
        assert_eq!(persisted.title, "Saved before OS lock");
        assert_eq!(persisted.text, "<p>Continuous typing preserved</p>");
    }

    #[test]
    fn test_os_lock_locks_after_timeout_when_frontend_never_responds() {
        let (_fixture, state, db_path, _) = make_state("os_lock_timeout");
        let db = create_database(&db_path, "secret".to_string()).unwrap();
        let session_id = db.session_id();
        *state.db.lock().unwrap() = Some(db);

        let _held = Arc::new(Mutex::new(None));
        let holder = Arc::clone(&_held);
        let mut terminal = None;
        let outcome = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_millis(40),
            |_session, deadline| {
                wait_for_flush_ack(
                    deadline,
                    move |notify| {
                        *holder.lock().unwrap() = Some(notify);
                    },
                    || true,
                    |()| {},
                )
            },
            |state, session, taken| {
                lock_diary_inner_for_session(
                    state,
                    Some(session),
                    LockCompletion::Detached,
                    Some(taken),
                )
            },
            |outcome| terminal = Some(outcome),
        )
        .unwrap();

        assert_eq!(
            outcome,
            OsLockOutcome::Locked {
                session: session_id,
                flush_confirmed: false
            }
        );
        assert_eq!(terminal, Some(outcome));
        assert!(
            state.db.lock().unwrap().is_none(),
            "journal must still lock when frontend never responds"
        );
    }

    #[test]
    fn test_os_lock_does_not_close_newer_session_unlocked_during_wait() {
        let (_fixture, state, db_path, backups_dir) = make_state("os_lock_session_changed");
        let db1 = create_database(&db_path, "secret".to_string()).unwrap();
        let session1 = db1.session_id();
        *state.db.lock().unwrap() = Some(db1);

        let mut terminal = None;
        let outcome = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_secs(1),
            |observed, _deadline| {
                assert_eq!(observed, session1);
                // Simulate manual lock + unlock of a newer session while OS lock waits.
                *state.db.lock().unwrap() = None;
                let db2 =
                    crate::db::open_database(&db_path, "secret".to_string(), &backups_dir).unwrap();
                assert_ne!(db2.session_id(), session1);
                *state.db.lock().unwrap() = Some(db2);
                false
            },
            |state, session, taken| {
                lock_diary_inner_for_session(
                    state,
                    Some(session),
                    LockCompletion::Detached,
                    Some(taken),
                )
            },
            |outcome| terminal = Some(outcome),
        )
        .unwrap();

        assert_eq!(outcome, OsLockOutcome::SessionChanged);
        assert_eq!(terminal, Some(OsLockOutcome::SessionChanged));
        assert!(
            state.db.lock().unwrap().is_some(),
            "a delayed OS lock for session 1 must never close session 2"
        );
    }

    #[test]
    fn test_os_lock_already_locked_closes_inspection_without_disturbing_db() {
        let (_fixture, state, _, _) = make_state("os_lock_already_locked");
        let mut flush_called = false;
        let mut terminal_called = false;

        let outcome = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_secs(1),
            |_, _| {
                flush_called = true;
                true
            },
            |_, _, _| unreachable!("lock_session must not run when already locked"),
            |_| terminal_called = true,
        )
        .unwrap();

        assert_eq!(outcome, OsLockOutcome::AlreadyLocked);
        assert!(!flush_called);
        assert!(!terminal_called);
    }

    #[test]
    fn test_os_lock_recovers_poisoned_db_mutex() {
        let (_fixture, state, db_path, _) = make_state("os_lock_poisoned_db");
        let db = create_database(&db_path, "secret".to_string()).unwrap();
        let session_id = db.session_id();
        *state.db.lock().unwrap() = Some(db);

        let panicked = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = state.db.lock().unwrap();
                    panic!("deliberately poisoning db mutex");
                })
                .join()
        });
        assert!(panicked.is_err());

        let outcome = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_millis(10),
            |_, _| false,
            |state, session, taken| {
                lock_diary_inner_for_session(
                    state,
                    Some(session),
                    LockCompletion::Detached,
                    Some(taken),
                )
            },
            |_| {},
        )
        .unwrap();

        assert_eq!(
            outcome,
            OsLockOutcome::Locked {
                session: session_id,
                flush_confirmed: false
            }
        );
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn test_os_lock_fail_closed_guard_locks_and_notifies_on_flush_or_lock_panic_and_error() {
        // 1. Panic during flush wait: guard locks target_session and delivers terminal notification.
        {
            let (_fixture, state, db_path, _) = make_state("os_lock_flush_panic");
            let db = create_database(&db_path, "secret".to_string()).unwrap();
            let session_id = db.session_id();
            *state.db.lock().unwrap() = Some(db);

            let terminal = Arc::new(Mutex::new(None));
            let terminal_clone = Arc::clone(&terminal);
            let panicked = std::panic::catch_unwind(AssertUnwindSafe(|| {
                let _ = auto_lock_after_flush_core(
                    &state,
                    Instant::now() + Duration::from_secs(1),
                    |_, _| panic!("simulated flush panic"),
                    |state, session, taken| {
                        lock_diary_inner_for_session(
                            state,
                            Some(session),
                            LockCompletion::Detached,
                            Some(taken),
                        )
                    },
                    move |outcome| *terminal_clone.lock().unwrap() = Some(outcome),
                );
            }));
            assert!(panicked.is_err());
            assert!(state.db.lock().unwrap().is_none());
            assert_eq!(
                *terminal.lock().unwrap(),
                Some(OsLockOutcome::Locked {
                    session: session_id,
                    flush_confirmed: false
                })
            );
        }

        // 2. Error returned by lock_session: guard still locks and delivers terminal notification.
        {
            let (_fixture, state, db_path, _) = make_state("os_lock_lock_error");
            let db = create_database(&db_path, "secret".to_string()).unwrap();
            let session_id = db.session_id();
            *state.db.lock().unwrap() = Some(db);

            let terminal = Arc::new(Mutex::new(None));
            let terminal_clone = Arc::clone(&terminal);
            let err = auto_lock_after_flush_core(
                &state,
                Instant::now() + Duration::from_secs(1),
                |_, _| true,
                |_state, _session, _taken| Err("simulated lock error".to_string()),
                move |outcome| *terminal_clone.lock().unwrap() = Some(outcome),
            )
            .unwrap_err();
            assert_eq!(err, "simulated lock error");
            assert!(state.db.lock().unwrap().is_none());
            assert_eq!(
                *terminal.lock().unwrap(),
                Some(OsLockOutcome::Locked {
                    session: session_id,
                    flush_confirmed: false
                })
            );
        }

        // 3. Panic AFTER taking the database connection through the production handoff path:
        //    `take_connection_and_snapshot_if_session` sets `taken` immediately on `db_guard.take()`,
        //    so a subsequent panic still reports `Locked` (never `SessionChanged`).
        {
            let (_fixture, state, db_path, _) = make_state("os_lock_panic_after_take");
            let db = create_database(&db_path, "secret".to_string()).unwrap();
            let session_id = db.session_id();
            *state.db.lock().unwrap() = Some(db);

            let terminal = Arc::new(Mutex::new(None));
            let terminal_clone = Arc::clone(&terminal);
            let panicked = std::panic::catch_unwind(AssertUnwindSafe(|| {
                let _ = auto_lock_after_flush_core(
                    &state,
                    Instant::now() + Duration::from_secs(1),
                    |_, _| true,
                    |state, session, taken| {
                        let _ = crate::commands::backup_triggers::take_connection_and_snapshot_if_session(
                            state,
                            crate::backup::SnapshotTrigger::Lock,
                            Some(session),
                            Some(taken),
                        );
                        panic!("simulated panic after production db_guard.take()");
                    },
                    move |outcome| *terminal_clone.lock().unwrap() = Some(outcome),
                );
            }));
            assert!(panicked.is_err());
            assert!(state.db.lock().unwrap().is_none());
            assert_eq!(
                *terminal.lock().unwrap(),
                Some(OsLockOutcome::Locked {
                    session: session_id,
                    flush_confirmed: false
                })
            );
        }
    }

    #[test]
    fn test_wait_for_flush_ack_unlistens_on_emit_panic() {
        let unlistened = Arc::new(AtomicBool::new(false));
        let unlistened_clone = Arc::clone(&unlistened);
        let panicked = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = wait_for_flush_ack(
                Instant::now() + Duration::from_secs(1),
                |_notify| 7u64,
                || panic!("simulated emit panic"),
                move |id| {
                    assert_eq!(id, 7);
                    unlistened_clone.store(true, Ordering::Release);
                },
            );
        }));
        assert!(panicked.is_err());
        assert!(unlistened.load(Ordering::Acquire));
    }

    #[test]
    fn test_os_lock_queued_event_preserves_original_deadline() {
        // An event whose arrival deadline has already passed when dequeued must not get a
        // fresh timeout budget.
        let expired_deadline = Instant::now() - Duration::from_millis(1);
        let start = Instant::now();
        let mut unlistened = false;
        let confirmed = wait_for_flush_ack(
            expired_deadline,
            |_notify| (),
            || true,
            |()| unlistened = true,
        );
        assert!(!confirmed);
        assert!(unlistened);
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn test_dispatch_os_lock_outcome_emits_expected_terminal_events() {
        let mut locked = Vec::new();
        let mut cancelled = Vec::new();

        dispatch_os_lock_outcome(
            OsLockOutcome::AlreadyLocked,
            "session lock",
            1,
            |r, s, u| locked.push((r, s, u)),
            |id| cancelled.push(id),
        );
        assert!(locked.is_empty() && cancelled.is_empty());

        dispatch_os_lock_outcome(
            OsLockOutcome::Locked {
                session: 10,
                flush_confirmed: true,
            },
            "session lock",
            2,
            |r, s, u| locked.push((r, s, u)),
            |id| cancelled.push(id),
        );
        dispatch_os_lock_outcome(
            OsLockOutcome::Locked {
                session: 11,
                flush_confirmed: false,
            },
            "system suspend",
            3,
            |r, s, u| locked.push((r, s, u)),
            |id| cancelled.push(id),
        );
        dispatch_os_lock_outcome(
            OsLockOutcome::SessionChanged,
            "session lock",
            4,
            |r, s, u| locked.push((r, s, u)),
            |id| cancelled.push(id),
        );

        assert_eq!(
            locked,
            vec![
                ("session lock", 10, None),
                ("system suspend", 11, Some(true))
            ]
        );
        assert_eq!(cancelled, vec![4]);
    }

    #[test]
    fn test_os_lock_worker_loop_recovers_from_panic_and_preserves_deadlines() {
        let (tx, rx) = mpsc::channel();
        let d1 = Instant::now() + Duration::from_millis(100);
        let d2 = Instant::now() + Duration::from_millis(200);
        tx.send(("session lock", d1)).unwrap();
        tx.send(("system suspend", d2)).unwrap();
        drop(tx);

        let mut seen = Vec::new();
        run_os_lock_worker_loop(rx, |id, reason, deadline| {
            seen.push((id, reason, deadline));
            if id == 1 {
                panic!("simulated panic in first OS lock event");
            }
        });

        assert_eq!(
            seen,
            vec![(1, "session lock", d1), (2, "system suspend", d2)]
        );
    }

    #[test]
    fn test_os_lock_cancels_active_scan_before_db_wait_and_preserves_pending_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("diary.db");
        let safety_dir = tmp.path().join("safety");
        let state = DiaryState::new(
            db_path.clone(),
            tmp.path().join("backups"),
            tmp.path().to_path_buf(),
        );
        let db = crate::db::create_database(&db_path, "pw-lock".into()).unwrap();
        let expected_sid = db.session_id();
        let entry_id = crate::db::insert_entry(
            &db,
            &crate::db::DiaryEntry {
                id: 0,
                date: "2026-12-27".into(),
                title: "Initial".into(),
                text: "<p>before-flush</p>".into(),
                word_count: 1,
                date_created: "2026-12-27T00:00:00Z".into(),
                date_updated: "2026-12-27T00:00:00Z".into(),
                metadata: None,
                locked: false,
            },
        )
        .unwrap();
        *state.db.lock().unwrap() = Some(db);

        let scan_gen = state.searches.admit().unwrap();
        let (holding_tx, holding_rx) = mpsc::channel();
        let (cancelled_tx, cancelled_rx) = mpsc::channel();

        let outcome = std::thread::scope(|scope| {
            // Thread 1: simulates an active search scan holding the database guard until
            // cancellation arrives (with a bounded 5s watchdog).
            scope.spawn(|| {
                let _db_guard = state.db.lock().unwrap();
                holding_tx.send(()).unwrap();
                let watchdog = Instant::now() + Duration::from_secs(5);
                while !state.searches.is_cancelled(scan_gen) {
                    assert!(
                        Instant::now() < watchdog,
                        "OS lock must cancel active search BEFORE waiting on db guard"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
                cancelled_tx.send(()).unwrap();
            });

            holding_rx.recv_timeout(Duration::from_secs(5)).unwrap();

            let deadline = Instant::now() + Duration::from_secs(5);
            let out = auto_lock_after_flush_core(
                &state,
                deadline,
                |session, _| {
                    assert_eq!(session, expected_sid);
                    // New search dispatched during flush must be rejected promptly.
                    assert_eq!(
                        state.searches.admit().unwrap_err(),
                        "Search cancelled",
                        "search admission must stay closed during flush"
                    );
                    // Required flush save is exempt and succeeds.
                    let ed_sess =
                        crate::commands::entries::EditorSession::try_from(session.to_string())
                            .unwrap();
                    ed_sess
                        .access(&state, |db| {
                            crate::db::update_entry(
                                db,
                                &crate::db::DiaryEntry {
                                    id: entry_id,
                                    date: "2026-12-27".into(),
                                    title: "Flushed".into(),
                                    text: "<p>saved-during-os-lock</p>".into(),
                                    word_count: 1,
                                    date_created: "2026-12-27T00:00:00Z".into(),
                                    date_updated: "2026-12-27T00:00:00Z".into(),
                                    metadata: None,
                                    locked: false,
                                },
                            )
                        })
                        .unwrap();
                    true
                },
                |state, session, taken| {
                    lock_diary_inner_for_session(
                        state,
                        Some(session),
                        LockCompletion::AwaitFileRelease,
                        Some(taken),
                    )
                },
                |_| {},
            )
            .unwrap();

            cancelled_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("scan must observe cancellation");
            out
        });

        assert_eq!(
            outcome,
            OsLockOutcome::Locked {
                session: expected_sid,
                flush_confirmed: true
            }
        );

        // Reopen journal: pending edit persisted and search works again after unlock.
        let reopened = crate::db::open_database(&db_path, "pw-lock".into(), &safety_dir).unwrap();
        let next_sid = reopened.session_id().to_string();
        *state.db.lock().unwrap() = Some(reopened);

        let next_gen = state
            .searches
            .admit()
            .expect("search admission must reopen");
        let next_tr = state.jobs.transitions().unwrap();
        let ed_sess = crate::commands::entries::EditorSession::try_from(next_sid).unwrap();
        let resp = crate::commands::search::run_search_with_transition(
            &state,
            ed_sess,
            next_gen,
            next_tr,
            "saved-during-os-lock",
        )
        .unwrap();
        assert_eq!(resp.total_matches, 1);
    }

    #[test]
    fn test_os_lock_reopens_search_admission_on_already_locked_and_error_exits() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("diary.db");
        let state = DiaryState::new(
            db_path.clone(),
            tmp.path().join("backups"),
            tmp.path().to_path_buf(),
        );

        // 1. AlreadyLocked exit reopens search admission.
        let out = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_secs(1),
            |_, _| panic!("flush must not run when already locked"),
            |_, _, _| panic!("lock must not run when already locked"),
            |_| {},
        )
        .unwrap();
        assert_eq!(out, OsLockOutcome::AlreadyLocked);
        assert!(state.searches.admit().is_ok());

        // 2. Error exit from lock_session reopens search admission (and fail-closed guard locks).
        let db = crate::db::create_database(&db_path, "pw".into()).unwrap();
        *state.db.lock().unwrap() = Some(db);
        let err = auto_lock_after_flush_core(
            &state,
            Instant::now() + Duration::from_secs(1),
            |_, _| false,
            |_, _, _| Err("simulated lock failure".into()),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(err, "simulated lock failure");
        assert!(state.searches.admit().is_ok());
        assert!(
            state.db.lock().unwrap().is_none(),
            "fail-closed guard must lock"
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
