//! Background copies and time-limited operations for backup folders that the user selected.
//!
//! Such a folder can be a disconnected share, where one file call can block for minutes and
//! cannot be interrupted. Two rules follow:
//!
//! 1. No code that holds a journal lock waits for the folder. The copy worker and every
//!    [`FolderOp`] run on their own thread and own everything they use.
//! 2. A caller stops waiting when an operation makes no progress for the time limit. The
//!    blocked thread stays until its call returns, but its [`OpIo`] is stopped, so it changes
//!    nothing after that.
//!
//! `slots` is a leaf lock: code that holds it takes no journal lock and does no file I/O.

use std::collections::HashMap;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use log::warn;

use crate::backup::external::{clean_staging, clean_unregistered, publish_pending, Step, StoreIo};
use crate::backup::ExternalStore;

/// How long an operation may make no progress. A copy reports progress for each block, so the
/// size of a journal does not count, only a folder that does not answer.
const NO_PROGRESS_LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(50);

pub(crate) const ERR_NO_ANSWER: &str = "The backup folder does not answer";
pub(crate) const ERR_BUSY: &str = "Another operation uses the backup folder now";

type Notify = Box<dyn Fn(&str) + Send + Sync>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every critical section here leaves the value consistent, and a backup must keep working
    // after an unrelated panic.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Progress and cancellation of one operation on the folder.
pub(crate) struct OpIo {
    /// Shared by all operations that started for the same location of a journal.
    epoch: Arc<AtomicBool>,
    stopped: AtomicBool,
    progress: Mutex<Instant>,
    limit: Duration,
    #[cfg(test)]
    hook: Option<Arc<dyn StoreIo>>,
}

impl OpIo {
    fn touch(&self) {
        *lock(&self.progress) = Instant::now();
    }

    fn stalled(&self) -> bool {
        lock(&self.progress).elapsed() >= self.limit
    }
}

impl StoreIo for OpIo {
    fn before(&self, _step: Step) -> io::Result<()> {
        self.touch();
        #[cfg(test)]
        if let Some(hook) = &self.hook {
            hook.before(_step)?;
            self.touch();
        }
        Ok(())
    }

    fn cancelled(&self) -> bool {
        self.epoch.load(Ordering::SeqCst) || self.stopped.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct Slot {
    epoch: Arc<AtomicBool>,
    worker: Option<Arc<OpIo>>,
    run_again: bool,
    /// Commits that need the worker to stay off.
    frozen: usize,
    /// The operation of the user, and whether it changes the folder setting.
    user_op: Option<(Arc<OpIo>, bool)>,
}

struct Inner {
    app: PathBuf,
    slots: Mutex<HashMap<String, Slot>>,
    changed: Condvar,
    notify: OnceLock<Notify>,
    limit: Mutex<Duration>,
    #[cfg(test)]
    hook: Mutex<Option<Arc<dyn StoreIo>>>,
}

impl Inner {
    fn new_io(&self, epoch: Arc<AtomicBool>) -> Arc<OpIo> {
        Arc::new(OpIo {
            epoch,
            stopped: AtomicBool::new(false),
            progress: Mutex::new(Instant::now()),
            limit: *lock(&self.limit),
            #[cfg(test)]
            hook: lock(&self.hook).clone(),
        })
    }

    /// The store and settings as they are saved now. The worker reads them after it has its
    /// epoch, so a change between both also cancels the run.
    fn run_once(&self, id: &str, io: &OpIo) {
        let Ok(journals) = crate::config::strict_journals(&self.app) else {
            return;
        };
        let Some(journal) = journals.iter().find(|j| j.id == id) else {
            return;
        };
        let (Some(store), Ok((db_path, _))) = (
            crate::config::external_store(&self.app, journal),
            crate::config::registered_paths(journal),
        ) else {
            return;
        };
        let retention = crate::config::user_backups_enabled(&self.app, Some(id));
        publish_pending(&store, &db_path, retention, io);
    }

    fn notify(&self, id: &str) {
        if let Some(notify) = self.notify.get() {
            notify(id);
        }
    }
}

/// The copy workers and user operations of all journals. Cloning gives the same registry.
#[derive(Clone)]
pub(crate) struct ExternalBackups(Arc<Inner>);

impl ExternalBackups {
    pub(crate) fn new(app: PathBuf) -> Self {
        Self(Arc::new(Inner {
            app,
            slots: Mutex::default(),
            changed: Condvar::new(),
            notify: OnceLock::new(),
            limit: Mutex::new(NO_PROGRESS_LIMIT),
            #[cfg(test)]
            hook: Mutex::new(None),
        }))
    }

    /// Sets what runs after each worker run, with the journal ID. Only the first call counts.
    pub(crate) fn on_change(&self, notify: impl Fn(&str) + Send + Sync + 'static) {
        let _ = self.0.notify.set(Box::new(notify));
    }

    /// The work at app start: removes local data without a registration and copies of an earlier
    /// run, then copies the backups that still wait. The files are encrypted, so no journal
    /// must be unlocked.
    pub(crate) fn start_up(&self) {
        let app = &self.0.app;
        if clean_unregistered(app).is_err() {
            warn!("Backup folder cleanup skipped");
        }
        clean_staging(app, SystemTime::now());
        for journal in crate::config::strict_journals(app).unwrap_or_default() {
            if let Some(store) = crate::config::external_store(app, &journal) {
                self.kick_if_pending(&store);
            }
        }
    }

    /// Starts a copy of the waiting backups. While a copy runs, it runs once more afterwards.
    /// Never blocks and never touches the folder on this thread.
    pub(crate) fn kick(&self, id: &str) {
        let mut slots = lock(&self.0.slots);
        let slot = slots.entry(id.to_owned()).or_default();
        if slot.frozen > 0 || slot.worker.is_some() {
            slot.run_again = true;
        } else {
            self.start(id, slot);
        }
    }

    /// Whether the journal is no longer registered. A configuration that cannot be read does
    /// not count as a removal, so a backup is then still made.
    pub(crate) fn is_removed(&self, id: &str) -> bool {
        crate::config::strict_journals(&self.0.app)
            .is_ok_and(|journals| journals.iter().all(|j| j.id != id))
    }

    /// Starts the worker when backups wait in the local queue. Reads the catalog only.
    pub(crate) fn kick_if_pending(&self, store: &ExternalStore) {
        if crate::backup::external::pending_count(store) > 0 {
            self.kick(store.journal_id());
        }
    }

    fn start(&self, id: &str, slot: &mut Slot) {
        slot.run_again = false;
        let io = self.0.new_io(Arc::clone(&slot.epoch));
        slot.worker = Some(Arc::clone(&io));
        let (this, id) = (self.clone(), id.to_owned());
        let spawned = std::thread::Builder::new()
            .name("backup-copy".into())
            .spawn(move || this.work(&id, &io));
        if spawned.is_err() {
            warn!("The backup copy could not start");
            slot.worker = None;
        }
    }

    fn work(&self, id: &str, io: &Arc<OpIo>) {
        loop {
            io.touch();
            if catch_unwind(AssertUnwindSafe(|| self.0.run_once(id, io))).is_err() {
                warn!("The backup copy stopped unexpectedly");
            }
            let again = {
                let mut slots = lock(&self.0.slots);
                let slot = slots.entry(id.to_owned()).or_default();
                // After a cancel, the slot belongs to a newer epoch.
                if !slot.worker.as_ref().is_some_and(|w| Arc::ptr_eq(w, io)) {
                    return;
                }
                let again = std::mem::take(&mut slot.run_again);
                if !again {
                    slot.worker = None;
                }
                again
            };
            self.0.changed.notify_all();
            self.0.notify(id);
            if !again {
                return;
            }
        }
    }

    /// Whether a copy runs for the journal, and whether it makes no progress.
    pub(crate) fn worker_state(&self, id: &str) -> (bool, bool) {
        let slots = lock(&self.0.slots);
        match slots.get(id).and_then(|s| s.worker.as_ref()) {
            Some(io) => (true, io.stalled()),
            None => (false, false),
        }
    }

    /// Waits until no copy runs for the journal, or until the copy makes no progress.
    pub(crate) fn wait(&self, id: &str) {
        let mut slots = lock(&self.0.slots);
        while let Some(io) = slots.get(id).and_then(|s| s.worker.as_ref()) {
            if io.stalled() {
                return;
            }
            slots = self
                .0
                .changed
                .wait_timeout(slots, POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Cancels every operation that started for the current location, and keeps new copies off
    /// until the guard drops. A cancelled copy, or one that is requested in between, starts then.
    pub(crate) fn cancel(&self, id: &str) -> Frozen {
        let mut slots = lock(&self.0.slots);
        let slot = slots.entry(id.to_owned()).or_default();
        std::mem::take(&mut slot.epoch).store(true, Ordering::SeqCst);
        slot.run_again |= slot.worker.take().is_some();
        slot.frozen += 1;
        drop(slots);
        self.0.changed.notify_all();
        Frozen {
            backups: self.clone(),
            id: id.to_owned(),
        }
    }

    /// Starts an operation of the user. A second one for the same journal is refused at once.
    pub(crate) fn begin(&self, id: &str) -> Result<FolderOp, String> {
        self.begin_as(id, false)
    }

    /// Starts a change of the folder. It may start although an operation that already gave up
    /// still blocks, because a folder that does not answer is a reason to select another one.
    pub(crate) fn begin_change(&self, id: &str) -> Result<FolderOp, String> {
        self.begin_as(id, true)
    }

    fn begin_as(&self, id: &str, change: bool) -> Result<FolderOp, String> {
        let mut slots = lock(&self.0.slots);
        let slot = slots.entry(id.to_owned()).or_default();
        if let Some((running, is_change)) = &slot.user_op {
            if !change || *is_change || !running.cancelled() {
                return Err(ERR_BUSY.into());
            }
        }
        // A change cancels the epoch itself, so it cannot depend on it.
        let epoch = if change {
            Arc::default()
        } else {
            Arc::clone(&slot.epoch)
        };
        let io = self.0.new_io(epoch);
        slot.user_op = Some((Arc::clone(&io), change));
        Ok(FolderOp {
            busy: Arc::new(Busy {
                slot: Some((self.clone(), id.to_owned())),
                io,
            }),
        })
    }

    /// An operation that belongs to no journal, only for the time limit.
    pub(crate) fn unbound(&self) -> FolderOp {
        FolderOp {
            busy: Arc::new(Busy {
                slot: None,
                io: self.0.new_io(Arc::default()),
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn set_test_io(&self, limit: Duration, hook: Option<Arc<dyn StoreIo>>) {
        *lock(&self.0.limit) = limit;
        *lock(&self.0.hook) = hook;
    }
}

pub(crate) struct Frozen {
    backups: ExternalBackups,
    id: String,
}

impl Drop for Frozen {
    fn drop(&mut self) {
        let mut slots = lock(&self.backups.0.slots);
        let slot = slots.entry(self.id.clone()).or_default();
        slot.frozen -= 1;
        if slot.frozen == 0 && slot.worker.is_none() && slot.run_again {
            self.backups.start(&self.id, slot);
        }
    }
}

/// Keeps the slot occupied until the last user goes away, which includes a thread that is
/// still blocked in a file call.
struct Busy {
    slot: Option<(ExternalBackups, String)>,
    io: Arc<OpIo>,
}

impl Drop for Busy {
    fn drop(&mut self) {
        let Some((backups, id)) = &self.slot else {
            return;
        };
        let mut slots = lock(&backups.0.slots);
        if let Some(slot) = slots.get_mut(id) {
            if slot
                .user_op
                .as_ref()
                .is_some_and(|(io, _)| Arc::ptr_eq(io, &self.io))
            {
                slot.user_op = None;
            }
        }
    }
}

/// One operation of the user. Call [`Self::run`] without journal locks for each slow phase, and
/// [`Self::ensure_active`] under the locks before the result is used.
pub(crate) struct FolderOp {
    busy: Arc<Busy>,
}

impl FolderOp {
    pub(crate) fn io(&self) -> &OpIo {
        &self.busy.io
    }

    /// Fails when the folder setting changed or the time limit passed since the start.
    pub(crate) fn ensure_active(&self) -> Result<(), String> {
        if self.io().cancelled() {
            return Err(crate::backup::external::CopyStatus::Cancelled
                .message()
                .into());
        }
        Ok(())
    }

    /// Runs `work` on its own thread and waits while it makes progress.
    ///
    /// After [`ERR_NO_ANSWER`] the operation is stopped. `work` may still run, and its result
    /// is dropped on its thread.
    pub(crate) fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&OpIo) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        self.io().touch();
        let (tx, rx) = mpsc::channel();
        let busy = Arc::clone(&self.busy);
        let thread = std::thread::Builder::new()
            .name("backup-folder".into())
            .spawn(move || {
                let busy = busy;
                // The drop of a result can still change the folder (a rollback), so a result
                // that nobody takes goes away before the slot is free.
                if let Err(unused) = tx.send(work(&busy.io)) {
                    drop(unused);
                }
            })
            .map_err(|_| "Background task failed")?;
        loop {
            match rx.recv_timeout(POLL) {
                Ok(result) => {
                    // The thread only releases the slot now. The next operation may start as
                    // soon as the caller has the result.
                    let _ = thread.join();
                    return result;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Background task failed".into())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.io().stalled() {
                        self.io().stopped.store(true, Ordering::SeqCst);
                        return Err(ERR_NO_ANSWER.into());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
