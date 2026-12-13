//! One native close owner. A window close (including Quit) must first obtain
//! a durable editor receipt. The snapshot budget only starts after that receipt.
use crate::{backup, commands::backup_triggers, DiaryState};
use log::warn;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::Duration;
use tauri::{Emitter, Listener, Manager, WebviewWindow};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(8);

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
            window.state::<DiaryState>().searches.cancel();
            if request_flush(&window, id) && snapshot_and_destroy(&window) {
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
