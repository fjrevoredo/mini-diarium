//! The cancel signal and progress of one import or export.
//!
//! See `docs/decisions/2026-12-imports-exports-any-size.md`.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

pub const ERR_CANCELLED: &str = "The operation was cancelled";

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTING: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct JobProgress {
    pub bytes_read: u64,
    pub bytes_total: u64,
    pub entries_done: u64,
    /// 0 when the number is not known, as for an import.
    pub entries_total: u64,
}

/// Shared by the thread that does the work and the callers that cancel it or show progress.
#[derive(Debug, Default)]
pub struct JobControl {
    state: AtomicU8,
    bytes_read: AtomicU64,
    bytes_total: AtomicU64,
    entries_done: AtomicU64,
    entries_total: AtomicU64,
}

impl JobControl {
    fn leave_running(&self, next: u8) -> bool {
        self.state
            .compare_exchange(RUNNING, next, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Returns `false` when the job already commits, so it will finish.
    pub fn cancel(&self) -> bool {
        self.leave_running(CANCELLED) || self.is_cancelled()
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.load(Ordering::SeqCst) == CANCELLED
    }

    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            return Err(ERR_CANCELLED.to_string());
        }
        Ok(())
    }

    /// Call directly before the result becomes permanent. After `Ok`, a cancel has no effect.
    pub fn begin_commit(&self) -> Result<(), String> {
        if self.leave_running(COMMITTING) {
            return Ok(());
        }
        self.check()
    }

    pub fn set_bytes_total(&self, total: u64) {
        self.bytes_total.store(total, Ordering::Relaxed);
    }

    pub fn add_bytes_read(&self, count: u64) {
        self.bytes_read.fetch_add(count, Ordering::Relaxed);
    }

    pub fn set_entries_total(&self, total: u64) {
        self.entries_total.store(total, Ordering::Relaxed);
    }

    pub fn add_entry(&self) {
        self.entries_done.fetch_add(1, Ordering::Relaxed);
    }

    pub fn progress(&self) -> JobProgress {
        JobProgress {
            bytes_read: self.bytes_read.load(Ordering::Relaxed),
            bytes_total: self.bytes_total.load(Ordering::Relaxed),
            entries_done: self.entries_done.load(Ordering::Relaxed),
            entries_total: self.entries_total.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_before_commit_wins() {
        let job = JobControl::default();
        assert!(job.check().is_ok());
        assert!(job.cancel());
        assert_eq!(job.begin_commit().unwrap_err(), ERR_CANCELLED);
        assert!(job.cancel(), "a second cancel reports the same result");
    }

    #[test]
    fn commit_before_cancel_wins() {
        let job = JobControl::default();
        job.begin_commit().unwrap();
        assert!(!job.cancel());
        assert!(job.check().is_ok());
    }
}
