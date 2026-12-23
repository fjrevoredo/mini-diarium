use crate::db::{self, DatabaseConnection, DiaryEntry};
use crate::import;
use log::error;

const MAX_IMPORT_FILE_SIZE: u64 = 100 * 1024 * 1024; // 100 MB

pub(crate) fn read_import_file(file_path: &str) -> Result<String, String> {
    let metadata = std::fs::metadata(file_path).map_err(|e| {
        let err = format!("Cannot access file: {}", e);
        error!("{}", err);
        err
    })?;
    if metadata.len() > MAX_IMPORT_FILE_SIZE {
        let err = format!(
            "File is too large ({} MB). Maximum supported size is 100 MB.",
            metadata.len() / 1_048_576
        );
        error!("{}", err);
        return Err(err);
    }
    std::fs::read_to_string(file_path).map_err(|e| {
        let err = format!("Failed to read file: {}", e);
        error!("{}", err);
        err
    })
}

/// Import result containing the number of entries imported
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ImportResult {
    pub entries_imported: usize,
    pub entries_skipped: usize,
}

/// Imports a list of entries into the database
///
/// Each entry always creates a new row (AUTOINCREMENT id). No merge logic. Every date is
/// checked before the first insert, and markup that the editor cannot store is removed.
/// All entries are stored in one transaction: after an error the journal is unchanged, so a
/// second try makes no duplicates.
pub(crate) fn import_entries(
    db: &DatabaseConnection,
    entries: Vec<DiaryEntry>,
) -> Result<ImportResult, String> {
    store_entries(db, import::prepare_entries(entries)?)
}

fn store_entries(
    db: &DatabaseConnection,
    mut entries: Vec<DiaryEntry>,
) -> Result<ImportResult, String> {
    let total = entries.len();
    // Skip entries with no meaningful content
    entries.retain(|entry| !entry.title.trim().is_empty() || !entry.text.trim().is_empty());
    db::insert_entries_with_images(db, &entries)?;

    Ok(ImportResult {
        entries_imported: entries.len(),
        entries_skipped: total - entries.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_database, DiaryEntry};

    fn create_test_entry(date: &str, title: &str, text: &str) -> DiaryEntry {
        let now = chrono::Utc::now().to_rfc3339();
        DiaryEntry {
            id: 0,
            date: date.to_string(),
            title: title.to_string(),
            text: text.to_string(),
            word_count: db::count_words(text),
            date_created: now.clone(),
            date_updated: now,
            metadata: None,
            locked: false,
        }
    }

    #[test]
    fn test_import_new_entries() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entries = vec![
            create_test_entry("2024-01-01", "Entry 1", "Text 1"),
            create_test_entry("2024-01-02", "Entry 2", "Text 2"),
        ];

        let result = import_entries(&db, entries).unwrap();

        assert_eq!(result.entries_imported, 2);
        assert_eq!(result.entries_skipped, 0);
    }

    #[test]
    fn test_import_stores_nothing_when_one_entry_fails() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        import_entries(&db, vec![create_test_entry("2024-01-01", "Old", "Old")]).unwrap();

        // Valid base64, but not an image: storing the second entry fails.
        let entries = vec![
            create_test_entry("2024-01-02", "Good", "Text"),
            create_test_entry(
                "2024-01-03",
                "Bad",
                r#"<p><img src="data:image/png;base64,bm90IGFuIGltYWdl" alt=""></p>"#,
            ),
        ];
        import_entries(&db, entries).unwrap_err();

        let stored = db::get_all_entries(&db).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].title, "Old");
        // The connection stays usable for the next try.
        let retry = vec![create_test_entry("2024-01-02", "Good", "Text")];
        assert_eq!(import_entries(&db, retry).unwrap().entries_imported, 1);
    }

    #[test]
    fn test_import_drops_foreign_attachment_refs() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entries = vec![create_test_entry(
            "2024-01-01",
            "Exported",
            r#"<p>See <span data-attachment-ref="3"></span> here</p>"#,
        )];
        import_entries(&db, entries).unwrap();

        let imported = db::get_entries_by_date(&db, "2024-01-01").unwrap();
        assert_eq!(imported[0].text, "<p>See  here</p>");
    }

    #[test]
    fn test_import_drops_foreign_image_id_refs() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        // A live image the foreign ref's id would otherwise name.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let anchor = create_test_entry(
            "2024-01-01",
            "Anchor",
            &format!(r#"<p><img src="data:image/png;base64,{png}" alt=""></p>"#),
        );
        let anchor_id = db::insert_entry_with_images(&db, &anchor).unwrap();
        let live_image_id = db::get_images_for_entry(&db, anchor_id).unwrap()[0].id;

        let entries = vec![create_test_entry(
            "2024-01-02",
            "Foreign",
            &format!(r#"<p>Text<img src="image-id://{live_image_id}" alt=""></p>"#),
        )];
        import_entries(&db, entries).unwrap();

        let imported = db::get_entries_by_date(&db, "2024-01-02").unwrap();
        assert_eq!(imported[0].text, "<p>Text</p>");
        assert!(
            db::get_images_for_entry(&db, imported[0].id)
                .unwrap()
                .is_empty(),
            "the imported entry must not link the unrelated live image"
        );
    }

    #[test]
    fn test_import_with_a_bad_date_stores_nothing() {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        let entries = vec![
            create_test_entry("2024-01-01", "Good", "Text"),
            create_test_entry("2024-02-30", "Bad", "Text"),
        ];
        let error = import_entries(&db, entries).unwrap_err();
        assert!(error.contains("Entry 2") && error.contains("invalid date"));
        assert!(db::get_all_entries(&db).unwrap().is_empty());
    }

    #[test]
    fn test_import_sanitizes_before_it_stores() {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        let entries = vec![
            create_test_entry(
                "2024-01-01",
                "HTML",
                r#"<style>*{}</style><p onclick="x()">a<img src="https://e.example/a.png"></p>"#,
            ),
            create_test_entry("2024-01-02", "", "<script>x</script>"),
        ];
        let result = import_entries(&db, entries).unwrap();
        assert_eq!((result.entries_imported, result.entries_skipped), (1, 1));
        assert_eq!(db::get_all_entries(&db).unwrap()[0].text, "<p>a</p>");
    }

    #[test]
    fn test_import_same_date_creates_duplicates() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        // Insert existing entry
        let existing = create_test_entry("2024-01-01", "Morning", "Had breakfast");
        db::insert_entry(&db, &existing).unwrap();

        // Import entry with same date — should create a second entry (no merge)
        let entries = vec![create_test_entry("2024-01-01", "Evening", "Had dinner")];

        let result = import_entries(&db, entries).unwrap();

        assert_eq!(result.entries_imported, 1);
        assert_eq!(result.entries_skipped, 0);

        // Both entries should exist on the same date
        let all = db::get_entries_by_date(&db, "2024-01-01").unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn test_import_file_at_size_limit() {
        use std::io::{Seek, SeekFrom, Write};
        let tmp = tempfile::Builder::new().suffix(".txt").tempfile().unwrap();
        // Seek to exactly MAX_IMPORT_FILE_SIZE - 1, then write one newline byte.
        // The file is MAX_IMPORT_FILE_SIZE bytes with a sparse null-padded interior
        // (valid UTF-8). The size check is `> MAX_IMPORT_FILE_SIZE` (strict), so
        // this file passes.
        let mut f = tmp.reopen().unwrap();
        f.seek(SeekFrom::Start(MAX_IMPORT_FILE_SIZE - 1)).unwrap();
        f.write_all(b"\n").unwrap();
        drop(f);
        let result = read_import_file(tmp.path().to_str().unwrap());
        assert!(
            result.is_ok(),
            "file at exactly the size limit should be accepted"
        );
    }

    #[test]
    fn test_import_file_over_size_limit() {
        use std::io::{Seek, SeekFrom, Write};
        let tmp = tempfile::Builder::new().suffix(".txt").tempfile().unwrap();
        // One byte over the limit — read_import_file must reject it before reading.
        let mut f = tmp.reopen().unwrap();
        f.seek(SeekFrom::Start(MAX_IMPORT_FILE_SIZE)).unwrap();
        f.write_all(b"\n").unwrap();
        drop(f);
        let result = read_import_file(tmp.path().to_str().unwrap());
        assert!(
            result.is_err(),
            "file over the size limit should be rejected"
        );
        assert!(
            result.unwrap_err().contains("too large"),
            "error message should mention 'too large'"
        );
    }

    #[test]
    fn test_import_empty_list() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let result = import_entries(&db, vec![]).unwrap();

        assert_eq!(result.entries_imported, 0);
        assert_eq!(result.entries_skipped, 0);
    }

    // NOTE: the image-normalization and Mini Diary JSON round-trip tests moved into the
    // core crate (`mini-diarium-core/src/import/mod.rs`), where `insert_entry_with_images`,
    // the `minidiary` parser, and the image-store internals live. See TODO-0077 (open-core
    // M2): the app calls only the curated `db` façade, so those tests can no longer reach a
    // raw connection or the (now `pub(crate)`) parser from here.
}
