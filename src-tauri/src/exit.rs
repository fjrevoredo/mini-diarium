//! One native close owner. While a journal is open, a window close (including Quit) must
//! first obtain a durable editor receipt, and the snapshot budget only starts after it.
//! Without an open journal no draft can be saved, so close does not depend on the WebView.
use crate::{
    backup, commands::backup_triggers, commands::jobs::AdmissionClosed, db::DatabaseConnection,
    DiaryState,
};
use log::warn;
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager, WebviewWindow, Wry};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(8);
const BACKUP_POLL: Duration = Duration::from_millis(25);

#[derive(Default)]
struct ExitGate {
    sequence: u64,
    active: Option<u64>,
}

impl ExitGate {
    fn begin(&mut self) -> Option<u64> {
        if self.active.is_some() {
            return None;
        }
        self.sequence += 1;
        self.active = Some(self.sequence);
        self.active
    }

    fn cancel(&mut self, id: u64) {
        if self.active == Some(id) {
            self.active = None;
        }
    }
}

/// Returns the connection guard only when it proves that no journal is open.
///
/// A busy mutex is not proof: a restore holds it while the slot is temporarily empty and
/// then installs a connection again. A poisoned but empty slot is proof, because `None` is
/// consistent whatever the panicking thread was doing.
fn closed_journal(state: &DiaryState) -> Option<MutexGuard<'_, Option<DatabaseConnection>>> {
    let guard = match state.db.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(error)) => error.into_inner(),
        Err(TryLockError::WouldBlock) => return None,
    };
    guard.is_none().then_some(guard)
}

/// Runs `close` without an editor receipt if no journal is open. `None` means that a journal
/// is open or in transition, so the caller still needs the receipt.
///
/// Call this on a worker thread: it waits up to `budget` for the snapshot of a recent lock.
/// `close` runs under the connection guard, so an unlock cannot install a journal between the
/// check and the close. `close` must therefore only queue work, never wait for the event loop:
/// the unlock commands run there and can be waiting for this guard.
fn close_without_journal(
    state: &DiaryState,
    budget: Duration,
    close: impl FnOnce() -> bool,
) -> Option<bool> {
    drop(closed_journal(state)?);
    let deadline = Instant::now() + budget;
    while matches!(state.backup_ops.try_lock(), Err(TryLockError::WouldBlock)) {
        if Instant::now() >= deadline {
            warn!("A backup operation exceeded the exit budget");
            break;
        }
        std::thread::sleep(BACKUP_POLL);
    }
    // The wait held no connection guard, so an unlock may have finished meanwhile.
    let _guard = closed_journal(state)?;
    Some(close())
}

fn request_flush(window: &WebviewWindow, id: u64) -> bool {
    let (send, receive) = mpsc::channel();
    let app = window.app_handle();
    // Register before sending. A late reply cannot reach a newer attempt's channel.
    let listener = app.once(format!("editor-flushed-{id}"), move |event| {
        let _ = send.send(event.payload() == "true");
    });
    let accepted = app.emit("flush-before-exit", id.to_string()).is_ok()
        && receive.recv_timeout(FLUSH_TIMEOUT) == Ok(true);
    app.unlisten(listener);
    accepted
}

fn snapshot_and_destroy(window: &WebviewWindow) -> bool {
    let state = window.state::<DiaryState>();
    if let Some(done) =
        backup_triggers::take_connection_and_snapshot(&state, backup::SnapshotTrigger::Lock)
    {
        if done
            .recv_timeout(backup_triggers::SHUTDOWN_SNAPSHOT_BUDGET)
            .is_err()
        {
            warn!("Exit snapshot exceeded its budget");
        }
    }
    if window.destroy().is_ok() {
        return true;
    }
    // The connection has already been taken. Never reactivate its old editor.
    let _ = window.emit(
        "journal-locked",
        serde_json::json!({"reason":"exit-failed"}),
    );
    false
}

/// Stops the work that can hold the journal, before the first wait for it.
pub(crate) fn cancel_work(state: &DiaryState) -> AdmissionClosed {
    state.searches.cancel();
    state.jobs.close()
}

/// Returns whether the window is on its way out. Runs on a worker thread.
fn try_close(window: &WebviewWindow, id: u64) -> bool {
    let state = window.state::<DiaryState>();
    // The admission opens again when the close is refused.
    let _no_jobs = cancel_work(&state);
    // `destroy` only posts to the event loop, as `close_without_journal` requires.
    let bypass = || {
        close_without_journal(&state, backup_triggers::SHUTDOWN_SNAPSHOT_BUDGET, || {
            window.destroy().is_ok()
        })
    };
    if let Some(closed) = bypass() {
        return closed;
    }
    if request_flush(window, id) {
        return snapshot_and_destroy(window);
    }
    // An automatic lock can close the journal while the receipt is pending.
    bypass().unwrap_or(false)
}

/// Quits through the window close, so the editor can save first.
pub(crate) fn request_quit(app: &AppHandle<Wry>) {
    match app.get_webview_window("main") {
        Some(window) => {
            if let Err(error) = window.close() {
                warn!("Quit could not request a window close: {error}");
            }
        }
        // The editor lives in the window. Without it there is no draft to wait for.
        None => app.exit(0),
    }
}

pub(crate) fn install(window: &WebviewWindow) {
    let gate = Arc::new(Mutex::new(ExitGate::default()));
    let target = window.clone();
    window.on_window_event(move |event| {
        let tauri::WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };
        // Even a duplicate must be prevented, or it bypasses the pending save.
        api.prevent_close();
        let Some(id) = gate.lock().unwrap_or_else(PoisonError::into_inner).begin() else {
            return;
        };
        let window = target.clone();
        let owner = Arc::clone(&gate);
        std::thread::spawn(move || {
            if try_close(&window, id) {
                return;
            }
            let _ = window.emit("exit-cancelled", id.to_string());
            owner
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .cancel(id);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::auth::test_helpers::make_state;
    use crate::db::create_database_auto;

    #[test]
    fn close_needs_no_receipt_without_a_journal() {
        let (_fixture, state, _, _) = make_state("exit_closed");
        let closed = close_without_journal(&state, Duration::ZERO, || {
            // An unlock must not be able to install a connection at this point.
            assert!(state.db.try_lock().is_err());
            true
        });
        assert_eq!(closed, Some(true));
        assert_eq!(
            close_without_journal(&state, Duration::ZERO, || false),
            Some(false),
            "a failed destroy must be reported so the attempt can be released"
        );
        assert!(state.db.try_lock().is_ok());
    }

    #[test]
    fn open_journal_still_requires_a_receipt() {
        let (_fixture, state, db_path, _) = make_state("exit_open");
        let db = create_database_auto(&db_path, &rand::random()).unwrap();
        *state.db.lock().unwrap() = Some(db);
        let closed = close_without_journal(&state, Duration::ZERO, || unreachable!());
        assert_eq!(closed, None);
        assert!(state.db.lock().unwrap().is_some());
    }

    #[test]
    fn journal_in_transition_still_requires_a_receipt() {
        let (_fixture, state, _, _) = make_state("exit_transition");
        // A restore holds the guard with an empty slot.
        let _restore = state.db.lock().unwrap();
        let closed = close_without_journal(&state, Duration::ZERO, || unreachable!());
        assert_eq!(closed, None);
    }

    #[test]
    fn unlock_during_the_backup_wait_revokes_the_bypass() {
        let (_fixture, state, db_path, _) = make_state("exit_unlock_race");
        let db = create_database_auto(&db_path, &rand::random()).unwrap();
        let backup = state.backup_ops.lock().unwrap();
        std::thread::scope(|scope| {
            let close = scope.spawn(|| {
                close_without_journal(&state, Duration::from_secs(30), || unreachable!())
            });
            // Lets the worker pass its first check. The result is the same if it has not.
            std::thread::sleep(BACKUP_POLL * 4);
            *state.db.lock().unwrap() = Some(db);
            drop(backup);
            assert_eq!(close.join().unwrap(), None);
        });
    }

    #[test]
    fn stalled_backup_cannot_strand_a_closed_journal() {
        let (_fixture, state, _, _) = make_state("exit_stalled_backup");
        let _backup = state.backup_ops.lock().unwrap();
        let closed = close_without_journal(&state, Duration::ZERO, || true);
        assert_eq!(closed, Some(true));
    }

    #[test]
    fn poisoned_empty_slot_cannot_strand_close() {
        let (_fixture, state, _, _) = make_state("exit_poisoned");
        let panicked = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = state.db.lock().unwrap();
                    panic!("deliberately poisoning this mutex for a test");
                })
                .join()
        });
        assert!(panicked.is_err());
        assert_eq!(
            close_without_journal(&state, Duration::ZERO, || true),
            Some(true)
        );
    }

    #[test]
    fn duplicate_close_and_expired_receipts_cannot_release_another_attempt() {
        let mut gate = ExitGate::default();
        let first = gate.begin().unwrap();
        assert_eq!(gate.begin(), None);
        gate.cancel(first);
        let retry = gate.begin().unwrap();
        assert_ne!(first, retry);
        gate.cancel(first);
        assert_eq!(gate.begin(), None);
        gate.cancel(retry);
        assert!(gate.begin().is_some());
    }
}
