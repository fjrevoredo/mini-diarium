//! Thin Tauri wrapper around the core search scan.
//!
//! The in-memory scan logic (decrypt entries, fold terms, build `<mark>` snippets) lives
//! in `mini_diarium_core::search`. This command layer only bridges IPC to it.
//!
//! The search interface contract (see root CLAUDE.md Gotcha #1) requires `SearchResult`,
//! `SearchResponse`, and `search_entries` to stay intact — they are re-exported here so
//! existing `commands::search::…` paths and the serde field names the frontend depends on
//! are unchanged.

use crate::commands::auth::{with_unlocked_db, DiaryState};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub(crate) struct SearchGeneration(AtomicU64);

impl SearchGeneration {
    pub(crate) fn cancel(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn current(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[tauri::command]
pub fn cancel_search(state: State<DiaryState>) {
    state.searches.cancel();
}

pub use mini_diarium_core::search::{SearchResponse, SearchResult};

/// Full-text search across decrypted entries.
///
/// # Security
/// Entries are field-level encrypted at rest; the core scan decrypts them in memory per
/// query and never persists a plaintext index. See `mini_diarium_core::search`.
#[tauri::command]
pub async fn search_entries(query: String, app: AppHandle) -> Result<SearchResponse, String> {
    let generation = app.state::<DiaryState>().searches.current();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<DiaryState>();
        run_search(&state, generation, &query)
    })
    .await
    .map_err(|_| "Search worker failed".to_string())?
}

fn run_search(state: &DiaryState, generation: u64, query: &str) -> Result<SearchResponse, String> {
    let cancelled = || state.searches.current() != generation;
    if cancelled() {
        return Err("Search cancelled".into());
    }
    with_unlocked_db(state, |db| {
        mini_diarium_core::search::search_entries_cancellable(db, query, cancelled)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_and_stale_worker_do_not_wait_for_database_or_backup() {
        let state = DiaryState::new(Default::default(), Default::default(), Default::default());
        let before = state.searches.current();
        let _backup = state.backup_ops.lock().unwrap();
        let _db = state.db.lock().unwrap();
        state.searches.cancel();
        assert_eq!(
            run_search(&state, before, "query").unwrap_err(),
            "Search cancelled"
        );
        assert_ne!(before, state.searches.current());
    }
}
