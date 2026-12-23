// The import itself is `mini_diarium_core::import::ImportRun`. These tests run it on a journal
// through the same façade as the app.
pub use mini_diarium_core::import::ImportResult;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, create_database, DatabaseConnection, DiaryEntry};
    use crate::import::{EntrySink, ImportReader, ImportRun, Unreadable};
    use crate::plugin::{ImportPlugin, PluginInfo};
    use std::sync::Arc;

    struct ListImporter(Vec<DiaryEntry>);

    impl ImportPlugin for ListImporter {
        fn info(&self) -> PluginInfo {
            PluginInfo::default()
        }

        fn import(&self, _input: ImportReader, sink: EntrySink) -> Result<(), String> {
            self.0.iter().cloned().try_for_each(|e| sink.add(e))
        }
    }

    fn import_entries(
        db: &DatabaseConnection,
        entries: Vec<DiaryEntry>,
    ) -> Result<ImportResult, String> {
        let file = tempfile::NamedTempFile::new().unwrap();
        let plugin = Arc::new(ListImporter(entries));
        ImportRun::start(plugin, file.path(), Arc::default())?.store(db, Unreadable::Refuse)
    }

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
