//! The daily headings of a journal: one ordered list of plain-text headings.
//!
//! The list is one `entry_templates` row with `kind = 'heading_list'`. Its body is an encrypted
//! JSON document `{ "v": 1, "headings": [...] }`. No row means an empty list. Heading text can
//! be private, so no error text of this module contains it.

use crate::db::queries::with_write_transaction;
use crate::db::schema::DatabaseConnection;
use rusqlite::{params, OptionalExtension};

/// The most headings a journal can have.
pub const MAX_DAILY_HEADINGS: usize = 20;
/// The most characters (not bytes) a heading can have.
pub const MAX_DAILY_HEADING_CHARS: usize = 200;

const KIND: &str = "heading_list";
const BODY_VERSION: u32 = 1;
const LABEL: &str = "daily headings";

/// Refusal when the stored list is damaged or has a body version this app does not know.
const ERR_UNREADABLE: &str = "The daily headings of this journal could not be read";

#[derive(serde::Serialize)]
struct Body<'a> {
    v: u32,
    headings: &'a [String],
}

#[derive(serde::Deserialize)]
struct StoredVersion {
    v: u32,
}

#[derive(serde::Deserialize)]
struct StoredBody {
    headings: Vec<String>,
}

/// Returns the daily headings in their order, or an empty list when the journal has none.
///
/// A list that cannot be read is an error, never an empty list: the caller could otherwise
/// show "no headings" and replace the stored data.
pub fn get_daily_headings(db: &DatabaseConnection) -> Result<Vec<String>, String> {
    let body: Option<Vec<u8>> = db
        .conn()
        .query_row(
            "SELECT body_encrypted FROM entry_templates WHERE kind = ?1 ORDER BY id LIMIT 1",
            [KIND],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to query daily headings: {}", e))?;
    let Some(body) = body else {
        return Ok(Vec::new());
    };

    // Fixed texts only: a `serde_json` error can quote the value it did not expect.
    let unreadable = || ERR_UNREADABLE.to_string();
    let json = super::decrypt_utf8(db.key(), &body, LABEL).map_err(|_| unreadable())?;
    let version: StoredVersion = serde_json::from_str(&json).map_err(|_| unreadable())?;
    if version.v != BODY_VERSION {
        return Err(unreadable());
    }
    let stored: StoredBody = serde_json::from_str(&json).map_err(|_| unreadable())?;
    Ok(stored.headings)
}

/// Replaces the daily headings and returns the list as stored (each heading trimmed).
///
/// Refuses an invalid list before any write. Also refuses when the stored list cannot be read,
/// so a list that a newer app wrote is never overwritten. An empty list deletes the row.
pub fn set_daily_headings(
    db: &DatabaseConnection,
    headings: &[String],
) -> Result<Vec<String>, String> {
    let headings = validate(headings)?;
    let body = serde_json::to_vec(&Body {
        v: BODY_VERSION,
        headings: &headings,
    })
    .map_err(|_| "Failed to encode daily headings".to_string())?;
    let body_encrypted = super::encrypt_for_storage(db.key(), &body, LABEL)?;
    let now = chrono::Utc::now().to_rfc3339();

    with_write_transaction(db, || {
        get_daily_headings(db)?;
        let write_failed = |e| format!("Failed to save daily headings: {}", e);
        if headings.is_empty() {
            db.conn()
                .execute("DELETE FROM entry_templates WHERE kind = ?1", [KIND])
                .map_err(write_failed)?;
            return Ok(());
        }
        let updated = db
            .conn()
            .execute(
                "UPDATE entry_templates SET body_encrypted = ?1, updated_at = ?2 WHERE kind = ?3",
                params![&body_encrypted, &now, KIND],
            )
            .map_err(write_failed)?;
        if updated == 0 {
            db.conn()
                .execute(
                    "INSERT INTO entry_templates (kind, body_encrypted, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?3)",
                    params![KIND, &body_encrypted, &now],
                )
                .map_err(write_failed)?;
        }
        Ok(())
    })?;
    Ok(headings)
}

fn validate(headings: &[String]) -> Result<Vec<String>, String> {
    if headings.len() > MAX_DAILY_HEADINGS {
        return Err(format!(
            "Too many daily headings (at most {})",
            MAX_DAILY_HEADINGS
        ));
    }
    headings
        .iter()
        .map(|heading| {
            let heading = heading.trim();
            if heading.is_empty() {
                return Err("A daily heading must not be empty".to_string());
            }
            // U+2028 and U+2029 break lines but are not control characters.
            if heading
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
            {
                return Err("A daily heading must be one line of text".to_string());
            }
            if heading.chars().count() > MAX_DAILY_HEADING_CHARS {
                return Err(format!(
                    "A daily heading is too long (at most {} characters)",
                    MAX_DAILY_HEADING_CHARS
                ));
            }
            Ok(heading.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::create_database;

    fn journal() -> (tempfile::TempDir, DatabaseConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db = create_database(dir.path().join("diary.db"), "pw".to_string()).unwrap();
        (dir, db)
    }

    fn list(headings: &[&str]) -> Vec<String> {
        headings.iter().map(|h| h.to_string()).collect()
    }

    fn row_count(db: &DatabaseConnection) -> i64 {
        db.conn()
            .query_row("SELECT COUNT(*) FROM entry_templates", [], |r| r.get(0))
            .unwrap()
    }

    fn stored_body(db: &DatabaseConnection) -> Vec<u8> {
        db.conn()
            .query_row("SELECT body_encrypted FROM entry_templates", [], |r| {
                r.get(0)
            })
            .unwrap()
    }

    /// Writes a body that this module would not write itself.
    fn store_raw_body(db: &DatabaseConnection, json: &str) {
        let body = crate::format::encrypt_for_storage(db.key(), json.as_bytes(), "test").unwrap();
        db.conn()
            .execute(
                "INSERT INTO entry_templates (kind, body_encrypted, created_at, updated_at)
                 VALUES ('heading_list', ?1, '', '')",
                [body],
            )
            .unwrap();
    }

    #[test]
    fn test_daily_headings_round_trip_keeps_order_duplicates_and_non_latin_text() {
        let (_dir, db) = journal();
        assert!(get_daily_headings(&db).unwrap().is_empty());

        let headings = list(&["Privat", "健康", "Бизнес", "Privat", "<b>&\"quoted\""]);
        assert_eq!(set_daily_headings(&db, &headings).unwrap(), headings);
        assert_eq!(get_daily_headings(&db).unwrap(), headings);

        let reordered = list(&["健康", "Privat"]);
        set_daily_headings(&db, &reordered).unwrap();
        assert_eq!(get_daily_headings(&db).unwrap(), reordered);
        assert_eq!(row_count(&db), 1, "a save replaces the row");
    }

    #[test]
    fn test_set_daily_headings_returns_the_trimmed_list() {
        let (_dir, db) = journal();
        let stored = set_daily_headings(&db, &list(&["  Health \n"])).unwrap();
        assert_eq!(stored, list(&["Health"]));
        assert_eq!(get_daily_headings(&db).unwrap(), stored);
    }

    #[test]
    fn test_an_empty_list_deletes_the_row() {
        let (_dir, db) = journal();
        set_daily_headings(&db, &list(&["Health"])).unwrap();
        assert!(set_daily_headings(&db, &[]).unwrap().is_empty());
        assert_eq!(row_count(&db), 0);
        assert!(get_daily_headings(&db).unwrap().is_empty());
    }

    #[test]
    fn test_set_daily_headings_accepts_the_limits_and_refuses_one_more() {
        let (_dir, db) = journal();
        // Four bytes and two UTF-16 units for each character: the limit counts code points.
        let longest = "🏃".repeat(MAX_DAILY_HEADING_CHARS);
        let full = vec![longest.clone(); MAX_DAILY_HEADINGS];
        assert_eq!(set_daily_headings(&db, &full).unwrap(), full);

        let too_many = vec!["a".to_string(); MAX_DAILY_HEADINGS + 1];
        assert!(set_daily_headings(&db, &too_many)
            .unwrap_err()
            .starts_with("Too many daily headings"));
        assert!(set_daily_headings(&db, &[format!("{longest}🏃")])
            .unwrap_err()
            .starts_with("A daily heading is too long"));
        assert_eq!(
            get_daily_headings(&db).unwrap(),
            full,
            "a refused save changes nothing"
        );
    }

    #[test]
    fn test_set_daily_headings_refuses_empty_and_multi_line_headings() {
        let (_dir, db) = journal();
        for empty in ["", "   ", "\n"] {
            assert_eq!(
                set_daily_headings(&db, &list(&["Health", empty])).unwrap_err(),
                "A daily heading must not be empty"
            );
        }
        for bad in ["a\nb", "a\tb", "a\u{0}b", "a\u{2028}b"] {
            assert_eq!(
                set_daily_headings(&db, &list(&[bad])).unwrap_err(),
                "A daily heading must be one line of text"
            );
        }
        assert_eq!(row_count(&db), 0);
    }

    #[test]
    fn test_the_stored_row_does_not_contain_the_heading_text() {
        let (_dir, db) = journal();
        set_daily_headings(&db, &list(&["Therapy"])).unwrap();
        let body = stored_body(&db);
        assert!(!body.windows(7).any(|w| w == b"Therapy"));
        assert!(!body.windows(8).any(|w| w == b"headings"));
    }

    #[test]
    fn test_an_unreadable_list_is_an_error_and_is_never_replaced() {
        for json in [
            r#"{"v":2,"sections":["Therapy"]}"#,
            r#"{"v":1,"headings":"Therapy"}"#,
            "Therapy",
        ] {
            let (_dir, db) = journal();
            store_raw_body(&db, json);
            let before = stored_body(&db);

            assert_eq!(get_daily_headings(&db).unwrap_err(), ERR_UNREADABLE);
            for new in [list(&["New"]), Vec::new()] {
                assert_eq!(set_daily_headings(&db, &new).unwrap_err(), ERR_UNREADABLE);
            }
            assert_eq!(stored_body(&db), before);
        }
    }
}
