//! Commands for the daily headings: one encrypted list of headings per journal.

use super::entries::EditorSession;
use crate::commands::auth::{with_unlocked_db, DiaryState};
use crate::db;
use tauri::AppHandle;

fn get_daily_headings_inner(state: &DiaryState) -> Result<Vec<String>, String> {
    with_unlocked_db(state, db::get_daily_headings)
}

/// Returns the daily headings of the open journal in their order.
#[tauri::command]
pub async fn get_daily_headings(app: AppHandle) -> Result<Vec<String>, String> {
    super::run_editor_command(app, get_daily_headings_inner).await
}

fn set_daily_headings_inner(
    headings: &[String],
    session: EditorSession,
    state: &DiaryState,
) -> Result<Vec<String>, String> {
    session.access(state, |db| db::set_daily_headings(db, headings))
}

/// Replaces the daily headings and returns the list as stored.
///
/// Bound to the caller's session: a save that starts before a journal switch must not write
/// the headings of one journal into another.
#[tauri::command]
pub async fn set_daily_headings(
    headings: Vec<String>,
    session: EditorSession,
    app: AppHandle,
) -> Result<Vec<String>, String> {
    super::run_editor_command(app, move |state| {
        set_daily_headings_inner(&headings, session, state)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(dir: &std::path::Path, name: &str) -> (db::DatabaseConnection, EditorSession) {
        let db = db::create_database_auto(dir.join(name), &rand::random()).unwrap();
        let session = EditorSession::try_from(db.session_id().to_string()).unwrap();
        (db, session)
    }

    fn locked_state() -> DiaryState {
        DiaryState::new(Default::default(), Default::default(), Default::default())
    }

    fn list(headings: &[&str]) -> Vec<String> {
        headings.iter().map(|h| h.to_string()).collect()
    }

    #[test]
    fn test_daily_headings_round_trip_on_an_unlocked_journal() {
        let dir = tempfile::tempdir().unwrap();
        let state = locked_state();
        let (db, session) = open(dir.path(), "a.db");
        *state.db.lock().unwrap() = Some(db);

        assert!(get_daily_headings_inner(&state).unwrap().is_empty());
        let saved =
            set_daily_headings_inner(&list(&[" Private ", "Health"]), session, &state).unwrap();
        assert_eq!(saved, list(&["Private", "Health"]));
        assert_eq!(get_daily_headings_inner(&state).unwrap(), saved);
    }

    #[test]
    fn test_daily_headings_are_refused_on_a_locked_journal() {
        let state = locked_state();
        let session = EditorSession::try_from("1".to_string()).unwrap();
        assert_eq!(
            get_daily_headings_inner(&state).unwrap_err(),
            "Journal must be unlocked"
        );
        assert!(set_daily_headings_inner(&list(&["Health"]), session, &state).is_err());
    }

    #[test]
    fn test_set_daily_headings_refuses_an_old_session() {
        let dir = tempfile::tempdir().unwrap();
        let state = locked_state();
        let (first, old_session) = open(dir.path(), "a.db");
        *state.db.lock().unwrap() = Some(first);
        let (second, session) = open(dir.path(), "b.db");
        *state.db.lock().unwrap() = Some(second);
        set_daily_headings_inner(&list(&["Second journal"]), session, &state).unwrap();

        assert_eq!(
            set_daily_headings_inner(&list(&["First journal"]), old_session, &state).unwrap_err(),
            "Journal session changed"
        );
        assert_eq!(
            get_daily_headings_inner(&state).unwrap(),
            list(&["Second journal"])
        );
    }
}
