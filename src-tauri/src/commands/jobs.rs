//! Admits one import or export at a time and cancels it before the journal goes away.
//!
//! Nothing here uses the `db` mutex, because a running job can hold it. See
//! `docs/decisions/2026-12-imports-exports-any-size.md`.

use super::auth::DiaryState;
use mini_diarium_core::job::{JobControl, JobProgress, ERR_CANCELLED};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::State;

pub(crate) const ERR_JOB_RUNNING: &str = "Another import or export is running";
const DEFAULT_TOKEN_JOB_TTL: Duration = Duration::from_secs(30);

struct TokenJob {
    id: String,
    token: String,
    session_id: u64,
    transitions: u64,
    lease_ttl: Duration,
    expires_at: Instant,
    control: Arc<JobControl>,
}

#[derive(Default)]
struct Slots {
    /// The number of [`AdmissionClosed`] guards that exist.
    closers: usize,
    running: Option<(String, Arc<JobControl>)>,
    /// A cross-command export job (e.g. PDF render spanning `print_entries` -> WebView ->
    /// `write_pdf_file`), bound to its initiating session and transition generation.
    token_job: Option<TokenJob>,
    /// A cancel can overtake the start of its job, because both are separate IPC calls.
    last_cancelled: Option<String>,
    /// Counts the calls of [`Jobs::close`]. An equal number means the same open journal.
    transitions: u64,
}

#[derive(Default)]
struct JobsInner {
    slots: Mutex<Slots>,
    /// Lock-free mirrors of `slots.closers` and `slots.transitions` so callers holding
    /// `db`/`paths` can check transition stability without inverting `jobs -> db` lock order.
    closers_atomic: AtomicUsize,
    transitions_atomic: AtomicU64,
}

#[derive(Clone, Default)]
pub(crate) struct Jobs(Arc<JobsInner>);

impl Jobs {
    fn slots(&self) -> MutexGuard<'_, Slots> {
        // Each change of `Slots` is one assignment, so a panic cannot leave it half done.
        self.0.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lock-free check that no transition is currently closing admission and the transition
    /// generation still equals `expected`. Safe to call while holding `db` or `paths`.
    pub(crate) fn is_transition_unchanged(&self, expected: u64) -> bool {
        self.0.closers_atomic.load(Ordering::Acquire) == 0
            && self.0.transitions_atomic.load(Ordering::Acquire) == expected
    }

    /// Admits a job. Call this before the work is scheduled, so that a lock between the two
    /// cancels it.
    pub(crate) fn begin(&self, id: String) -> Result<RunningJob, String> {
        let mut slots = self.slots();
        if slots.closers > 0 || slots.last_cancelled.as_ref() == Some(&id) {
            return Err(ERR_CANCELLED.to_string());
        }
        Self::gc_dead_token_job(&mut slots);
        if slots.running.is_some() || slots.token_job.is_some() {
            return Err(ERR_JOB_RUNNING.to_string());
        }
        let control = Arc::new(JobControl::default());
        slots.running = Some((id, Arc::clone(&control)));
        Ok(RunningJob {
            jobs: self.clone(),
            control,
        })
    }

    fn gc_dead_token_job(slots: &mut Slots) {
        if let Some(ref tj) = slots.token_job {
            if tj.transitions != slots.transitions
                || tj.control.is_cancelled()
                || Instant::now() >= tj.expires_at
            {
                tj.control.cancel();
                slots.token_job = None;
            }
        }
    }

    /// Admits a cross-command job token bound to `(session_id, transitions)` with a bounded
    /// lease so a renderer loss without a journal transition cannot wedge jobs indefinitely.
    pub(crate) fn begin_token_job(
        &self,
        id: String,
        session_id: u64,
    ) -> Result<(String, Arc<JobControl>), String> {
        self.begin_token_job_with_ttl(id, session_id, DEFAULT_TOKEN_JOB_TTL)
    }

    pub(crate) fn begin_token_job_with_ttl(
        &self,
        id: String,
        session_id: u64,
        ttl: Duration,
    ) -> Result<(String, Arc<JobControl>), String> {
        let mut slots = self.slots();
        if slots.closers > 0 || slots.last_cancelled.as_ref() == Some(&id) {
            return Err(ERR_CANCELLED.to_string());
        }
        Self::gc_dead_token_job(&mut slots);
        if slots.running.is_some() || slots.token_job.is_some() {
            return Err(ERR_JOB_RUNNING.to_string());
        }
        let control = Arc::new(JobControl::default());
        let token = crate::config::generate_journal_id();
        slots.token_job = Some(TokenJob {
            id,
            token: token.clone(),
            session_id,
            transitions: slots.transitions,
            lease_ttl: ttl,
            expires_at: Instant::now() + ttl,
            control: Arc::clone(&control),
        });
        Ok((token, control))
    }

    /// Fast, non-blocking check whether `token` is still active for `expected_session`.
    /// Call before creating any staging file and between write chunks so a cancelled or stale
    /// job never writes plaintext to disk.
    pub(crate) fn is_token_job_valid(&self, token: &str, expected_session: u64) -> bool {
        let mut slots = self.slots();
        if slots.closers > 0 {
            return false;
        }
        Self::gc_dead_token_job(&mut slots);
        slots.token_job.as_ref().is_some_and(|tj| {
            tj.token == token
                && tj.session_id == expected_session
                && tj.transitions == slots.transitions
                && !tj.control.is_cancelled()
        })
    }

    /// Validates `token` against the initiating session and transition generation, runs
    /// `commit` serialized against [`Jobs::close`], and retires only the matching token.
    ///
    /// `commit` MUST be a fast, bounded operation (e.g. an atomic rename on the same volume)
    /// and MUST NOT perform slow directory syncs, config reads, or acquire `backup_ops`/`db`,
    /// so OS-lock admission closure is never delayed.
    pub(crate) fn validate_and_commit_token_job<F>(
        &self,
        token: &str,
        expected_session: u64,
        commit: F,
    ) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        let mut slots = self.slots();
        if slots.closers > 0 {
            if slots.token_job.as_ref().is_some_and(|tj| tj.token == token) {
                slots.token_job = None;
            }
            return Err(ERR_CANCELLED.to_string());
        }
        Self::gc_dead_token_job(&mut slots);
        let valid = slots.token_job.as_ref().is_some_and(|tj| {
            tj.token == token
                && tj.session_id == expected_session
                && tj.transitions == slots.transitions
                && !tj.control.is_cancelled()
        });
        if !valid {
            return Err(ERR_CANCELLED.to_string());
        }
        let result = commit();
        if slots.token_job.as_ref().is_some_and(|tj| tj.token == token) {
            slots.token_job = None;
        }
        result
    }

    /// Retires the active token job if and only if its token matches `token`.
    pub(crate) fn retire_token_job(&self, token: &str) {
        let mut slots = self.slots();
        if slots.token_job.as_ref().is_some_and(|tj| tj.token == token) {
            slots.token_job = None;
        }
    }

    /// Cancels the running job and refuses new ones until the guard drops.
    ///
    /// Every path that locks, switches, replaces, moves or closes the journal calls this
    /// before it waits for `backup_ops` or `db`.
    #[must_use = "the admission opens again when the guard drops"]
    pub(crate) fn close(&self) -> AdmissionClosed {
        let mut slots = self.slots();
        slots.closers += 1;
        slots.transitions += 1;
        self.0
            .closers_atomic
            .store(slots.closers, Ordering::Release);
        self.0
            .transitions_atomic
            .store(slots.transitions, Ordering::Release);
        if let Some((_, control)) = &slots.running {
            control.cancel();
        }
        if let Some(tj) = slots.token_job.take() {
            tj.control.cancel();
        }
        AdmissionClosed(self.clone())
    }

    /// The number of lock, switch and similar paths until now, or `None` while one runs.
    pub(crate) fn transitions(&self) -> Option<u64> {
        let slots = self.slots();
        (slots.closers == 0).then_some(slots.transitions)
    }

    fn cancel(&self, id: String) {
        let mut slots = self.slots();
        let mut matched = false;
        if let Some((running, control)) = &slots.running {
            if *running == id {
                control.cancel();
                matched = true;
            }
        }
        if let Some(ref tj) = slots.token_job {
            if tj.id == id {
                tj.control.cancel();
                slots.token_job = None;
                matched = true;
            }
        }
        if !matched {
            slots.last_cancelled = Some(id);
        }
    }

    fn progress(&self, id: &str) -> Option<JobProgress> {
        let mut slots = self.slots();
        if let Some(p) = slots
            .running
            .as_ref()
            .filter(|(running, _)| running == id)
            .map(|(_, control)| control.progress())
        {
            return Some(p);
        }
        Self::gc_dead_token_job(&mut slots);
        if let Some(ref mut tj) = slots.token_job {
            if tj.id == id {
                // Live renderer polling renews the lease so legitimate long PDF renders
                // never expire, while an abandoned renderer stops polling and expires quickly.
                tj.expires_at = Instant::now() + tj.lease_ttl;
                return Some(tj.control.progress());
            }
        }
        None
    }
}

/// Ends the job when it drops.
pub(crate) struct RunningJob {
    jobs: Jobs,
    pub(crate) control: Arc<JobControl>,
}

impl Drop for RunningJob {
    fn drop(&mut self) {
        self.jobs.slots().running = None;
    }
}

pub(crate) struct AdmissionClosed(Jobs);

impl Drop for AdmissionClosed {
    fn drop(&mut self) {
        let mut slots = self.0.slots();
        slots.closers -= 1;
        self.0
             .0
            .closers_atomic
            .store(slots.closers, Ordering::Release);
    }
}

/// Cancels the job, or refuses it if it has not started yet.
#[tauri::command]
pub fn cancel_job(job_id: String, state: State<DiaryState>) {
    state.jobs.cancel(job_id);
}

/// The progress of a job, or nothing if it does not run.
#[tauri::command]
pub fn get_job_progress(job_id: String, state: State<DiaryState>) -> Option<JobProgress> {
    state.jobs.progress(&job_id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::commands::auth::test_helpers::make_state;
    use crate::commands::auth::{self, lock_diary_inner};
    use crate::db::{create_database, create_database_auto};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// How long a path may wait for a job that holds the journal. The job polls every 5 ms;
    /// the rest is for a busy test machine.
    const BOUND: Duration = Duration::from_secs(10);

    /// Runs `path` while a job holds `db` until it is cancelled. Fails if the job was not
    /// cancelled in time.
    pub(crate) fn assert_cancels_job<T: Send>(
        state: &DiaryState,
        path: impl FnOnce(&DiaryState) -> T + Send,
    ) -> T {
        let job = state.jobs.begin("held".into()).unwrap();
        let (holds, held) = mpsc::channel();
        let result = std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                let _db = state.db.lock().unwrap();
                holds.send(()).unwrap();
                let start = Instant::now();
                while !job.control.is_cancelled() {
                    if start.elapsed() > BOUND {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                true
            });
            held.recv().unwrap();
            let result = path(state);
            assert!(worker.join().unwrap(), "the path must cancel the job first");
            result
        });
        // The admission is open again after the path, also when it failed.
        drop(state.jobs.begin("next".into()).unwrap());
        result
    }

    fn open_state(name: &str) -> (auth::test_helpers::TestFixture, DiaryState) {
        let (fixture, state, db_path, _) = make_state(name);
        *state.db.lock().unwrap() = Some(create_database(&db_path, "test".into()).unwrap());
        (fixture, state)
    }

    #[test]
    fn a_lock_cancels_the_job_that_holds_the_journal() {
        let (_fixture, state) = open_state("jobs_lock");
        assert!(assert_cancels_job(&state, lock_diary_inner).unwrap());
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn a_job_that_was_queued_before_a_lock_does_not_run_in_the_next_journal() {
        let (fixture, state) = open_state("jobs_queued");
        let job = state.jobs.begin("queued".into()).unwrap();
        lock_diary_inner(&state).unwrap();
        *state.db.lock().unwrap() =
            Some(create_database_auto(fixture.path().join("other.db"), &rand::random()).unwrap());
        assert_eq!(job.control.check().unwrap_err(), ERR_CANCELLED);
        assert_eq!(job.control.begin_commit().unwrap_err(), ERR_CANCELLED);
    }

    #[test]
    fn a_command_that_waited_for_a_job_does_not_run_in_another_journal() {
        let (fixture, state) = open_state("jobs_waiting");
        let open = |state: &DiaryState| {
            let path = fixture.path().join("other.db");
            *state.db.lock().unwrap() = Some(create_database_auto(path, &rand::random()).unwrap());
        };
        let create_tag = |called| {
            auth::with_unlocked_db(auth::JournalRef::called_at(&state, called), |db| {
                crate::db::create_tag(db, "tag").map(|_| ())
            })
        };
        create_tag(state.jobs.transitions()).unwrap();

        let called = state.jobs.transitions();
        lock_diary_inner(&state).unwrap();
        open(&state);
        assert_eq!(create_tag(called).unwrap_err(), "Journal session changed");

        // A call in the middle of a lock or switch belongs to no journal.
        let closing = state.jobs.close();
        let called = state.jobs.transitions();
        assert!(create_tag(called).is_err());
        drop(closing);
        assert!(create_tag(called).is_err());

        create_tag(state.jobs.transitions()).unwrap();
    }

    #[test]
    fn one_job_runs_at_a_time() {
        let jobs = Jobs::default();
        let first = jobs.begin("1".into()).unwrap();
        assert_eq!(jobs.begin("2".into()).err().unwrap(), ERR_JOB_RUNNING);
        drop(first);
        jobs.begin("3".into()).unwrap();
    }

    #[test]
    fn admission_stays_closed_until_the_last_guard_drops() {
        let jobs = Jobs::default();
        let outer = jobs.close();
        drop(jobs.close());
        assert_eq!(jobs.begin("1".into()).err().unwrap(), ERR_CANCELLED);
        drop(outer);
        jobs.begin("2".into()).unwrap();
    }

    #[test]
    fn a_cancel_that_overtakes_its_job_refuses_only_that_job() {
        let jobs = Jobs::default();
        jobs.cancel("early".into());
        assert_eq!(jobs.begin("early".into()).err().unwrap(), ERR_CANCELLED);
        let job = jobs.begin("other".into()).unwrap();
        jobs.cancel("unrelated".into());
        assert!(!job.control.is_cancelled());
        jobs.cancel("other".into());
        assert!(job.control.is_cancelled());
    }

    #[test]
    fn progress_is_visible_only_for_the_running_job() {
        let jobs = Jobs::default();
        assert_eq!(jobs.progress("1"), None);
        let job = jobs.begin("1".into()).unwrap();
        job.control.add_entry();
        assert_eq!(jobs.progress("1").unwrap().entries_done, 1);
        assert_eq!(jobs.progress("2"), None);
    }

    #[test]
    fn a_job_ends_when_its_thread_panics() {
        let jobs = Jobs::default();
        let job = jobs.begin("1".into()).unwrap();
        let panicked = std::thread::spawn(move || {
            let _job = job;
            panic!("deliberately panicking in a job for a test");
        })
        .join();
        assert!(panicked.is_err());
        jobs.begin("2".into()).unwrap();
    }

    #[test]
    fn a_folder_move_cancels_the_job() {
        let (fixture, state) = open_state("jobs_move");
        let sess = state
            .db
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .session_id()
            .to_string();
        let target = fixture.path().join("moved");
        std::fs::create_dir(&target).unwrap();
        let (was_unlocked, result) = assert_cancels_job(&state, |state| {
            auth::move_from_open_journal(target.to_str().unwrap(), state, true, Some(sess.as_str()))
        });
        result.unwrap();
        assert!(was_unlocked);
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn a_reset_cancels_the_job() {
        let (_fixture, state) = open_state("jobs_reset");
        assert!(assert_cancels_job(&state, auth::reset_diary_inner).unwrap());
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn a_restore_cancels_the_job_also_when_it_fails() {
        let (_fixture, state) = open_state("jobs_restore");
        assert_cancels_job(&state, |state| {
            crate::commands::backup::restore_backup_inner("missing.db".to_string(), state)
        })
        .unwrap_err();
    }

    #[test]
    fn a_switch_cancels_the_job() {
        let (_fixture, state) = open_state("jobs_switch");
        assert_cancels_job(&state, |state| {
            auth::switch_journal_inner("missing".into(), state)
        })
        .unwrap_err();
    }

    #[test]
    fn removing_the_open_journal_cancels_the_job() {
        let (_fixture, state) = open_state("jobs_remove");
        state.paths.lock().unwrap().journal_id = Some("j1".into());
        assert_cancels_job(&state, |state| {
            auth::remove_registration("j1", false, 0, state, || {
                lock_diary_inner(state).map(|_| ())
            })
        })
        // The test journal is open but not in the list.
        .unwrap_err();
        assert!(state.db.lock().unwrap().is_none());
    }

    #[test]
    fn a_window_close_cancels_the_job() {
        let (_fixture, state) = open_state("jobs_exit");
        assert_cancels_job(&state, |state| {
            let _no_jobs = crate::exit::cancel_work(state);
            drop(state.db.lock().unwrap());
        });
    }

    #[test]
    fn the_admission_is_open_after_each_path_that_opens_a_journal() {
        let (_fixture, state, _, _) = make_state("jobs_open");
        let admits = || drop(state.jobs.begin("1".into()).unwrap());
        auth::perform_unlock(auth::UnlockMode::Password("wrong".into()), &state).unwrap_err();
        admits();
        *state.db.lock().unwrap() =
            Some(create_database(&state.paths().unwrap().db_path, "test".into()).unwrap());
        lock_diary_inner(&state).unwrap();
        admits();
        auth::perform_unlock(auth::UnlockMode::Password("test".into()), &state).unwrap();
        admits();
    }

    #[test]
    fn expired_token_job_recovers_after_renderer_loss_without_transition() {
        let jobs = Jobs::default();
        // 1. Live renderer polling renews the lease past its initial TTL.
        let (live_token, _live_ctrl) = jobs
            .begin_token_job_with_ttl("pdf-live".into(), 42, Duration::from_millis(35))
            .unwrap();
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(20));
            assert!(jobs.progress("pdf-live").is_some());
        }
        assert!(
            jobs.is_token_job_valid(&live_token, 42),
            "renewed lease must remain valid while renderer polls progress"
        );
        jobs.retire_token_job(&live_token);

        // 2. Abandoned renderer stops polling -> lease expires without a journal transition.
        let (token, _control) = jobs
            .begin_token_job_with_ttl("pdf-orphan".into(), 42, Duration::from_millis(15))
            .unwrap();
        assert_eq!(
            jobs.begin("blocked".into()).err().as_deref(),
            Some(ERR_JOB_RUNNING),
            "active lease must block concurrent jobs"
        );
        std::thread::sleep(Duration::from_millis(30));
        assert!(
            !jobs.is_token_job_valid(&token, 42),
            "expired lease must not validate"
        );
        // A new job is admitted without any journal lock/switch transition.
        let next = jobs.begin("recovered".into()).unwrap();
        drop(next);
    }
}
