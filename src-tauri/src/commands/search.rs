//! Thin Tauri wrapper around the core search scan.
//!
//! The in-memory scan logic (decrypt entries, fold terms, build `<mark>` snippets) lives
//! in `mini_diarium_core::search`. This command layer only bridges IPC to it.
//!
//! The search interface contract (see `src-tauri/AGENTS.md` "Search") requires `SearchResult`,
//! `SearchResponse`, and `search_entries` to stay intact — they are re-exported here so
//! existing `commands::search::…` paths and the serde field names the frontend depends on
//! are unchanged.

use super::{auth::DiaryState, entries::EditorSession};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
struct SearchSlots {
    generation: u64,
    closers: usize,
}

#[derive(Clone, Default)]
pub(crate) struct SearchGeneration(Arc<Mutex<SearchSlots>>);

impl SearchGeneration {
    fn slots(&self) -> std::sync::MutexGuard<'_, SearchSlots> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn cancel(&self) {
        self.slots().generation += 1;
    }

    /// Closes search admission and cancels any active scan until the returned guard drops.
    ///
    /// Scoped RAII ensures early returns (`AlreadyLocked`, errors) and panics always reopen
    /// search admission once the transition ends.
    #[must_use = "search admission reopens when the guard drops"]
    pub(crate) fn close(&self) -> SearchAdmissionClosed {
        let mut slots = self.slots();
        slots.closers += 1;
        slots.generation += 1;
        SearchAdmissionClosed(self.clone())
    }

    /// Admits a new search if admission is open, returning its generation token.
    pub(crate) fn admit(&self) -> Result<u64, String> {
        let slots = self.slots();
        if slots.closers > 0 {
            return Err("Search cancelled".into());
        }
        Ok(slots.generation)
    }

    pub(crate) fn is_cancelled(&self, generation: u64) -> bool {
        let slots = self.slots();
        slots.closers > 0 || slots.generation != generation
    }

    #[cfg(test)]
    pub(crate) fn current(&self) -> u64 {
        self.slots().generation
    }
}

pub(crate) struct SearchAdmissionClosed(SearchGeneration);

impl Drop for SearchAdmissionClosed {
    fn drop(&mut self) {
        let mut slots = self.0.slots();
        slots.closers = slots.closers.saturating_sub(1);
    }
}

#[tauri::command]
pub fn cancel_search(state: State<DiaryState>) {
    state.searches.cancel();
}

pub use mini_diarium_core::search::{SearchResponse, SearchResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SearchAdmission {
    generation: u64,
    transition: u64,
}

/// Full-text search across decrypted entries.
///
/// # Security
/// Entries are field-level encrypted at rest; the core scan decrypts them in memory per
/// query and never persists a plaintext index. See `mini_diarium_core::search`.
#[tauri::command]
pub async fn search_entries(
    query: String,
    session: EditorSession,
    app: AppHandle,
) -> Result<SearchResponse, String> {
    // Capture admission tokens synchronously before queueing the blocking worker so a
    // cancellation or job transition arriving while queued still aborts the scan.
    let admission = admit_search(&app.state::<DiaryState>());
    super::run_blocking(app, move |app| {
        run_admitted_search(&app.state::<DiaryState>(), admission, session, &query)
    })
    .await
}

fn admit_search(state: &DiaryState) -> Result<SearchAdmission, String> {
    let generation = state.searches.admit()?;
    let transition = state
        .jobs
        .transitions()
        .ok_or_else(|| "Search cancelled".to_string())?;
    Ok(SearchAdmission {
        generation,
        transition,
    })
}

fn run_admitted_search(
    state: &DiaryState,
    admission: Result<SearchAdmission, String>,
    session: EditorSession,
    query: &str,
) -> Result<SearchResponse, String> {
    let admission = admission?;
    run_search_with_transition(
        state,
        session,
        admission.generation,
        admission.transition,
        query,
    )
}

pub(crate) fn run_search_with_transition(
    state: &DiaryState,
    session: EditorSession,
    generation: u64,
    transition: u64,
    query: &str,
) -> Result<SearchResponse, String> {
    let cancelled =
        || state.searches.is_cancelled(generation) || state.jobs.transitions() != Some(transition);
    if cancelled() {
        return Err("Search cancelled".into());
    }
    session.access(state, |db| {
        // Recheck admission and transition generation under the database guard before scanning.
        if cancelled() {
            return Err("Search cancelled".into());
        }
        mini_diarium_core::search::search_entries_cancellable(db, query, cancelled)
    })
}

#[cfg(test)]
fn run_search(
    state: &DiaryState,
    session: EditorSession,
    generation: u64,
    query: &str,
) -> Result<SearchResponse, String> {
    let transition = state
        .jobs
        .transitions()
        .ok_or_else(|| "Search cancelled".to_string())?;
    run_search_with_transition(state, session, generation, transition, query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_refuses_a_replaced_connection_even_with_current_generation() {
        let tmp = tempfile::tempdir().unwrap();
        let state = DiaryState::new(Default::default(), Default::default(), Default::default());
        let open =
            |name| crate::db::create_database_auto(tmp.path().join(name), &rand::random()).unwrap();
        let first = open("first.db");
        let session = EditorSession::try_from(first.session_id().to_string()).unwrap();
        *state.db.lock().unwrap() = Some(first);
        let generation = state.searches.current();
        assert_eq!(
            run_search(&state, session, generation, "query")
                .unwrap()
                .total_matches,
            0
        );
        *state.db.lock().unwrap() = Some(open("second.db"));
        assert_eq!(
            run_search(&state, session, generation, "query").unwrap_err(),
            "Journal session changed"
        );
    }

    #[test]
    fn cancellation_and_stale_worker_do_not_wait_for_database_or_backup() {
        let state = DiaryState::new(Default::default(), Default::default(), Default::default());
        let before = state.searches.current();
        let _backup = state.backup_ops.lock().unwrap();
        let _db = state.db.lock().unwrap();
        state.searches.cancel();
        assert_eq!(
            run_search(
                &state,
                EditorSession::try_from("1".to_string()).unwrap(),
                before,
                "query"
            )
            .unwrap_err(),
            "Search cancelled"
        );
        assert_ne!(before, state.searches.current());
    }

    #[test]
    fn cancellation_between_admission_and_worker_execution_aborts_search() {
        let tmp = tempfile::tempdir().unwrap();
        let state = DiaryState::new(Default::default(), Default::default(), Default::default());
        let db =
            crate::db::create_database_auto(tmp.path().join("diary.db"), &rand::random()).unwrap();
        let session = EditorSession::try_from(db.session_id().to_string()).unwrap();
        *state.db.lock().unwrap() = Some(db);

        // Admit before cancellation (mirrors search_entries capturing tokens before run_blocking).
        let admission = admit_search(&state);
        assert!(admission.is_ok());

        // Cancel while the worker is still queued.
        state.searches.cancel();

        // Worker execution must abort with "Search cancelled" rather than scanning.
        assert_eq!(
            run_admitted_search(&state, admission, session, "query").unwrap_err(),
            "Search cancelled"
        );

        // A freshly admitted search after cancellation succeeds.
        let fresh = admit_search(&state);
        assert_eq!(
            run_admitted_search(&state, fresh, session, "query")
                .unwrap()
                .total_matches,
            0
        );

        // Admission captured while closed stays rejected even if the closer drops before worker runs.
        let closed_guard = state.searches.close();
        let rejected = admit_search(&state);
        drop(closed_guard);
        assert_eq!(
            run_admitted_search(&state, rejected, session, "query").unwrap_err(),
            "Search cancelled"
        );
    }
}
