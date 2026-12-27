use crate::commands::auth::{parse_confirmed_session, with_unlocked_db, JournalRef};
use crate::db::{self, Tag};
use tauri::AppHandle;

fn with_session_db<'a, F, T>(
    journal: impl Into<JournalRef<'a>>,
    session: &str,
    f: F,
) -> Result<T, String>
where
    F: FnOnce(&crate::db::DatabaseConnection) -> Result<T, String>,
{
    let expected = parse_confirmed_session(session)?;
    with_unlocked_db(journal, |db| {
        if db.session_id() != expected {
            return Err("Journal selection changed".to_string());
        }
        f(db)
    })
}

#[tauri::command]
pub async fn create_tag(session: String, name: String, app: AppHandle) -> Result<Tag, String> {
    super::run_journal_command(app, move |journal| {
        with_session_db(journal, &session, |db| db::create_tag(db, &name))
    })
    .await
}

#[tauri::command]
pub async fn get_all_tags(app: AppHandle) -> Result<Vec<Tag>, String> {
    super::run_editor_command(app, move |state| with_unlocked_db(state, db::get_all_tags)).await
}

#[tauri::command]
pub async fn rename_tag(
    session: String,
    id: i64,
    name: String,
    app: AppHandle,
) -> Result<(), String> {
    super::run_journal_command(app, move |journal| {
        with_session_db(journal, &session, |db| db::rename_tag(db, id, &name))
    })
    .await
}

#[tauri::command]
pub async fn delete_tag(session: String, id: i64, app: AppHandle) -> Result<(), String> {
    super::run_journal_command(app, move |journal| {
        with_session_db(journal, &session, |db| db::delete_tag(db, id))
    })
    .await
}

/// Pure inner of `add_tag_to_entry` — takes a [`JournalRef`] so it can be tested without Tauri.
pub(crate) fn add_tag_to_entry_inner<'a>(
    session: &str,
    entry_id: i64,
    tag_id: i64,
    journal: impl Into<JournalRef<'a>>,
) -> Result<(), String> {
    // Core refuses a locked entry with `db::ERR_ENTRY_LOCKED` (TODO-0071).
    with_session_db(journal, session, |db| {
        db::add_tag_to_entry(db, entry_id, tag_id)
    })
}

#[tauri::command]
pub async fn add_tag_to_entry(
    session: String,
    entry_id: i64,
    tag_id: i64,
    app: AppHandle,
) -> Result<(), String> {
    super::run_journal_command(app, move |journal| {
        add_tag_to_entry_inner(&session, entry_id, tag_id, journal)
    })
    .await
}

/// Pure inner of `remove_tag_from_entry` — takes a [`JournalRef`] so it can be tested without Tauri.
pub(crate) fn remove_tag_from_entry_inner<'a>(
    session: &str,
    entry_id: i64,
    tag_id: i64,
    journal: impl Into<JournalRef<'a>>,
) -> Result<(), String> {
    // Core refuses a locked entry with `db::ERR_ENTRY_LOCKED` (TODO-0071).
    with_session_db(journal, session, |db| {
        db::remove_tag_from_entry(db, entry_id, tag_id)
    })
}

#[tauri::command]
pub async fn remove_tag_from_entry(
    session: String,
    entry_id: i64,
    tag_id: i64,
    app: AppHandle,
) -> Result<(), String> {
    super::run_journal_command(app, move |journal| {
        remove_tag_from_entry_inner(&session, entry_id, tag_id, journal)
    })
    .await
}

#[tauri::command]
pub async fn get_tags_for_entry(entry_id: i64, app: AppHandle) -> Result<Vec<Tag>, String> {
    super::run_editor_command(app, move |state| {
        with_unlocked_db(state, |db| db::get_tags_for_entry(db, entry_id))
    })
    .await
}

#[tauri::command]
pub async fn get_entry_dates_by_tag(tag_id: i64, app: AppHandle) -> Result<Vec<String>, String> {
    super::run_editor_command(app, move |state| {
        with_unlocked_db(state, |db| db::get_entry_dates_by_tag(db, tag_id))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::auth::DiaryState;
    use crate::db::{create_database, DiaryEntry};
    use std::path::PathBuf;

    fn state_with_db(db: crate::db::DatabaseConnection, name: &str) -> DiaryState {
        let state = DiaryState::new(
            PathBuf::from(format!("test_tags_{}.db", name)),
            PathBuf::from(format!("test_tags_{}_backups", name)),
            PathBuf::from("."),
        );
        *state.db.lock().unwrap() = Some(db);
        state
    }

    fn insert_entry_return_id(db: &crate::db::DatabaseConnection, date: &str) -> i64 {
        let now = "2024-01-01T00:00:00Z".to_string();
        let entry = DiaryEntry {
            id: 0,
            date: date.to_string(),
            title: "T".to_string(),
            text: "<p>content</p>".to_string(),
            word_count: 1,
            date_created: now.clone(),
            date_updated: now,
            metadata: None,
            locked: false,
        };
        db::insert_entry(db, &entry).unwrap()
    }

    #[test]
    fn test_add_tag_to_locked_entry_is_rejected() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        let session = db.session_id().to_string();
        let entry_id = insert_entry_return_id(&db, "2024-06-01");
        let tag = db::create_tag(&db, "work").unwrap();
        db::set_entry_locked(&db, entry_id, true).unwrap();
        let state = state_with_db(db, "add_locked");

        let err = add_tag_to_entry_inner(&session, entry_id, tag.id, &state).unwrap_err();
        assert_eq!(err, "entry is locked");

        // No association was created.
        let db_guard = state.db.lock().unwrap();
        let tags = db::get_tags_for_entry(db_guard.as_ref().unwrap(), entry_id).unwrap();
        assert!(tags.is_empty(), "locked entry must not gain a tag");
    }

    #[test]
    fn test_remove_tag_from_locked_entry_is_rejected() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        let session = db.session_id().to_string();
        let entry_id = insert_entry_return_id(&db, "2024-06-02");
        let tag = db::create_tag(&db, "personal").unwrap();
        // Associate the tag while still unlocked, then lock.
        db::add_tag_to_entry(&db, entry_id, tag.id).unwrap();
        db::set_entry_locked(&db, entry_id, true).unwrap();
        let state = state_with_db(db, "remove_locked");

        let err = remove_tag_from_entry_inner(&session, entry_id, tag.id, &state).unwrap_err();
        assert_eq!(err, "entry is locked");

        // The tag association survived the rejected removal.
        let db_guard = state.db.lock().unwrap();
        let tags = db::get_tags_for_entry(db_guard.as_ref().unwrap(), entry_id).unwrap();
        assert_eq!(tags.len(), 1, "locked entry must keep its tag");
    }

    #[test]
    fn test_add_tag_to_unlocked_entry_succeeds() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        let session = db.session_id().to_string();
        let entry_id = insert_entry_return_id(&db, "2024-06-03");
        let tag = db::create_tag(&db, "idea").unwrap();
        let state = state_with_db(db, "add_unlocked");

        add_tag_to_entry_inner(&session, entry_id, tag.id, &state).unwrap();

        let db_guard = state.db.lock().unwrap();
        let tags = db::get_tags_for_entry(db_guard.as_ref().unwrap(), entry_id).unwrap();
        assert_eq!(tags.len(), 1);
    }

    #[test]
    fn test_stale_session_tag_mutation_rejected_across_matching_entry_ids() {
        // Two distinct journals both have entry_id = 1 and tag_id = 1.
        let tmp_a = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let tmp_b = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db_a = create_database(tmp_a.path().to_str().unwrap(), "a".into()).unwrap();
        let session_a = db_a.session_id().to_string();
        let entry_a = insert_entry_return_id(&db_a, "2024-06-04");
        let tag_a = db::create_tag(&db_a, "alpha").unwrap();

        let db_b = create_database(tmp_b.path().to_str().unwrap(), "b".into()).unwrap();
        let entry_b = insert_entry_return_id(&db_b, "2024-06-04");
        let tag_b = db::create_tag(&db_b, "bravo").unwrap();
        assert_eq!(entry_a, entry_b);
        assert_eq!(tag_a.id, tag_b.id);

        // Journal B is now open, while a delayed tag mutation arrives carrying Journal A's session.
        let state = state_with_db(db_b, "stale_session");
        let err = add_tag_to_entry_inner(&session_a, entry_b, tag_b.id, &state).unwrap_err();
        assert_eq!(err, "Journal selection changed");

        // Journal B's entry must remain untagged.
        let db_guard = state.db.lock().unwrap();
        let tags = db::get_tags_for_entry(db_guard.as_ref().unwrap(), entry_b).unwrap();
        assert!(tags.is_empty(), "stale session must never tag journal B");
    }
}
