use super::lock::ensure_entry_unlocked;
use super::timeline::preview_from_html;
use super::{count_words, encrypt_metadata, get_entry_by_id, DiaryEntry, EntryMetadata};
use crate::db::queries::with_write_transaction;
use crate::db::schema::DatabaseConnection;
use rusqlite::params;

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub enum SaveOutcome {
    Saved,
    ProtectedClear,
}

/// An automatic editor save cannot silently clear persisted text. The check
/// and image/link replacement share a transaction, including attachment changes.
pub fn save_editor_entry(
    db: &DatabaseConnection,
    id: i64,
    title: &str,
    text: &str,
    metadata: Option<EntryMetadata>,
) -> Result<SaveOutcome, String> {
    if !super::is_blank_entry_text(title, text) {
        update_entry_with_images(db, id, title, text, metadata)?;
        return Ok(SaveOutcome::Saved);
    }
    with_write_transaction(db, || {
        ensure_entry_unlocked(db, id)?;
        let stored = get_entry_by_id(db, id)?.ok_or("Entry not found")?;
        if !super::is_blank_entry_text(&stored.title, &stored.text)
            && !crate::db::queries::attachments::entry_has_attachments(db, id)?
        {
            return Ok(SaveOutcome::ProtectedClear);
        }
        update_entry_with_images(db, id, title, text, metadata)?;
        Ok(SaveOutcome::Saved)
    })
}

/// Updates an entry and atomically extracts any embedded images.
///
/// Refuses a locked entry with `Err(ERR_ENTRY_LOCKED)` and changes nothing.
/// Runs as one write unit (`with_write_transaction`): standalone it is its own transaction,
/// inside a caller's unit it nests as a savepoint, and any failure rolls the unit back so the
/// long-lived DiaryState connection is never left in a half-open transaction.
/// `update_entry` is called internally (not a hand-rolled UPDATE) so
/// `entry_metadata_encrypted` is preserved correctly.
pub fn update_entry_with_images(
    db: &DatabaseConnection,
    id: i64,
    title: &str,
    text: &str,
    metadata: Option<EntryMetadata>,
) -> Result<(), String> {
    with_write_transaction(db, || {
        ensure_entry_unlocked(db, id)?;
        let (rewritten, image_ids) =
            crate::db::queries::images::extract_and_replace_image_refs(text, db)?;
        crate::db::queries::images::replace_entry_image_links(db, id, &image_ids)?;

        let now = chrono::Utc::now().to_rfc3339();
        let word_count = count_words(&rewritten);
        let mut entry =
            get_entry_by_id(db, id)?.ok_or_else(|| format!("No entry found with id: {}", id))?;
        entry.title = title.to_string();
        entry.text = rewritten;
        entry.word_count = word_count;
        entry.date_updated = now;
        entry.metadata = metadata;
        update_entry(db, &entry)
    })
}

/// Updates an existing entry in the database by id
///
/// A crate-internal primitive: it does **not** check the entry lock or update the image
/// links, because `insert_entry_with_images` uses it on the row it has just created.
/// Content saves go through `update_entry_with_images`, which does both. The `db` façade
/// exports this function only with the `test-support` feature (test fixtures and benches).
///
/// # Arguments
/// * `db` - Database connection with encryption key
/// * `entry` - The diary entry with updated data (id field identifies which entry to update)
pub fn update_entry(db: &DatabaseConnection, entry: &DiaryEntry) -> Result<(), String> {
    let title_encrypted =
        crate::db::queries::encrypt_for_storage(db.key(), entry.title.as_bytes(), "title")?;
    let text_encrypted =
        crate::db::queries::encrypt_for_storage(db.key(), entry.text.as_bytes(), "text")?;
    let metadata_encrypted = encrypt_metadata(db, &entry.metadata)?;
    let preview = preview_from_html(&entry.text);
    let preview_enc =
        crate::db::queries::encrypt_for_storage(db.key(), preview.as_bytes(), "entry_preview")?;

    // Update in database using id
    let rows_affected = db
        .conn()
        .execute(
            "UPDATE entries
             SET title_encrypted = ?1, text_encrypted = ?2, word_count = ?3, date_updated = ?4,
                 entry_metadata_encrypted = ?5, preview_enc = ?6
             WHERE id = ?7",
            params![
                &title_encrypted,
                &text_encrypted,
                entry.word_count,
                &entry.date_updated,
                &metadata_encrypted,
                &preview_enc,
                entry.id,
            ],
        )
        .map_err(|e| format!("Failed to update entry: {}", e))?;

    if rows_affected == 0 {
        return Err(format!("No entry found with id: {}", entry.id));
    }

    // Search index hook: call search module's index_entry() here when implemented.

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use crate::db::schema::create_database;
    use rusqlite::params;

    #[test]
    fn editor_protects_title_and_body_and_preserves_timestamp() {
        let tmp = tempfile::tempdir().unwrap();
        let db = create_database(
            tmp.path().join("editor.db"),
            rand::random::<u128>().to_string(),
        )
        .unwrap();
        for (title, text) in [("title", ""), ("", "<p>text</p>")] {
            let mut entry = create_test_entry("2024-02-10");
            entry.title = title.into();
            entry.text = text.into();
            let id = insert_entry(&db, &entry).unwrap();
            assert_eq!(
                save_editor_entry(&db, id, "", "<p><br></p>", None).unwrap(),
                SaveOutcome::ProtectedClear
            );
            let unchanged = get_entry_by_id(&db, id).unwrap().unwrap();
            assert_eq!(unchanged.title, title);
            assert_eq!(unchanged.text, text);
            assert_eq!(unchanged.date_updated, entry.date_updated);
            let metadata = Some(EntryMetadata {
                font_family: None,
                font_size: Some(18.0),
            });
            assert_eq!(
                save_editor_entry(&db, id, title, text, metadata.clone()).unwrap(),
                SaveOutcome::Saved
            );
            assert_eq!(
                get_entry_by_id(&db, id).unwrap().unwrap().metadata,
                metadata
            );
        }
    }

    #[test]
    fn test_update_entry_by_id() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-02-10");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let mut updated = get_entry_by_id(&db, id).unwrap().unwrap();
        updated.title = "Updated Title".to_string();
        updated.text = "Updated text content.".to_string();
        updated.word_count = 3;
        updated.date_updated = "2024-02-11T15:00:00Z".to_string();
        update_entry(&db, &updated).unwrap();

        let retrieved = get_entry_by_id(&db, id).unwrap().unwrap();
        assert_eq!(retrieved.title, "Updated Title");
        assert_eq!(retrieved.text, "Updated text content.");
        assert_eq!(retrieved.word_count, 3);
    }

    #[test]
    fn test_update_nonexistent_entry() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = DiaryEntry {
            id: 99999,
            date: "2024-03-20".to_string(),
            title: "Ghost".to_string(),
            text: "Ghost entry".to_string(),
            word_count: 2,
            date_created: "2024-03-20T00:00:00Z".to_string(),
            date_updated: "2024-03-20T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        };
        let result = update_entry(&db, &entry);

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("No entry found"));
    }

    #[test]
    fn test_save_entry_extracts_images_atomically() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-09-01");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let html = tiny_png_html();
        update_entry_with_images(&db, id, "Title", &html, None).unwrap();

        // Text must contain image-id:// and NOT data:
        let saved = get_entry_by_id(&db, id).unwrap().unwrap();
        assert!(
            saved.text.contains("image-id://"),
            "saved text must contain image-id:// ref"
        );
        assert!(
            !saved.text.contains("data:image"),
            "saved text must not contain data URL"
        );

        // images table must have 1 row
        let img_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(img_count, 1, "one image row must exist");

        // entry_images must have 1 row linked to the entry
        let link_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM entry_images WHERE entry_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(link_count, 1, "one entry_images row must link to the entry");
    }

    #[test]
    fn test_save_entry_no_images_unchanged() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-09-02");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let text = "<p>Just text, no images.</p>";
        update_entry_with_images(&db, id, "Title", text, None).unwrap();

        let saved = get_entry_by_id(&db, id).unwrap().unwrap();
        assert_eq!(saved.text, text);

        let img_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            img_count, 0,
            "no images should be stored for text-only entries"
        );
    }

    #[test]
    fn test_save_entry_idempotent_same_image() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-09-03");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let html = tiny_png_html();
        update_entry_with_images(&db, id, "T", &html, None).unwrap();
        update_entry_with_images(&db, id, "T", &html, None).unwrap();

        let img_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            img_count, 1,
            "re-saving same image must not create a second row"
        );
    }

    fn image_fixture() -> (tempfile::TempDir, crate::db::DatabaseConnection, i64) {
        let tmp = tempfile::tempdir().unwrap();
        let db =
            crate::db::create_database_auto(tmp.path().join("links.db"), &rand::random()).unwrap();
        let mut entry = create_test_entry("2024-09-03");
        entry.text = tiny_png_html();
        let id = insert_entry_with_images(&db, &entry).unwrap();
        (tmp, db, id)
    }

    #[test]
    fn unchanged_image_links_are_not_rewritten() {
        let (_tmp, db, id) = image_fixture();
        db.conn()
            .execute_batch(
                "CREATE TEMP TRIGGER reject_unlink BEFORE DELETE ON entry_images
            BEGIN SELECT RAISE(ABORT, 'unexpected unlink'); END;
            CREATE TEMP TRIGGER reject_link BEFORE INSERT ON entry_images
            BEGIN SELECT RAISE(ABORT, 'unexpected link'); END;",
            )
            .unwrap();
        let text = get_entry_by_id(&db, id).unwrap().unwrap().text;
        update_entry_with_images(&db, id, "edited", &text, None).unwrap();
        assert_eq!(get_entry_by_id(&db, id).unwrap().unwrap().title, "edited");
    }

    #[test]
    fn failed_entry_write_restores_removed_link_and_blob() {
        let (_tmp, db, id) = image_fixture();
        db.conn()
            .execute_batch(
                "CREATE TEMP TRIGGER fail_write BEFORE UPDATE ON entries
            BEGIN SELECT RAISE(ABORT, 'forced write failure'); END;",
            )
            .unwrap();
        let result = update_entry_with_images(&db, id, "edited", "text only", None);
        assert!(result.unwrap_err().contains("forced write failure"));
        assert_eq!(crate::db::get_images_for_entry(&db, id).unwrap().len(), 1);
    }

    #[test]
    fn ordinary_writes_ignore_unrelated_orphans_and_preserve_shared_images() {
        use crate::db::queries::images::{
            cleanup_orphaned_images, test_support::valid_jpeg_bytes, upsert_image,
        };
        let (_tmp, db, first) = image_fixture();
        let image = crate::db::get_images_for_entry(&db, first).unwrap()[0].id;
        let orphan = upsert_image(&db, "image/jpeg", &valid_jpeg_bytes()).unwrap();
        let exists = |id| crate::db::get_image_by_id(&db, id).unwrap().is_some();
        let mut entry = create_test_entry("2024-09-04");
        entry.text = tiny_png_html();
        let second = insert_entry_with_images(&db, &entry).unwrap();
        update_entry_with_images(&db, first, "changed", "text only", None).unwrap();
        assert!(exists(image));
        assert!(crate::db::delete_entry_by_id(&db, second).unwrap());
        assert!(!exists(image));
        assert!(exists(orphan));
        cleanup_orphaned_images(&db).unwrap();
        assert!(!exists(orphan));
    }

    #[test]
    fn test_save_entry_remove_image() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-09-04");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        update_entry_with_images(&db, id, "T", &tiny_png_html(), None).unwrap();
        let img_count_before: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(img_count_before, 1);

        // Re-save without the image
        update_entry_with_images(&db, id, "T", "<p>no image now</p>", None).unwrap();
        let img_count_after: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(img_count_after, 0, "orphaned image must be deleted");
    }

    #[test]
    fn test_save_entry_metadata_preserved() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2024-09-05");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let meta = Some(EntryMetadata {
            font_family: Some("Merriweather".to_string()),
            font_size: Some(16.0),
        });
        update_entry_with_images(&db, id, "T", "<p>text</p>", meta).unwrap();

        let saved = get_entry_by_id(&db, id).unwrap().unwrap();
        let m = saved.metadata.as_ref().expect("metadata must be preserved");
        assert_eq!(m.font_family.as_deref(), Some("Merriweather"));
        assert_eq!(m.font_size, Some(16.0));
    }

    /// Two distinct images in one entry must both end up in entry_images and both be
    /// resolved to data URLs by resolve_image_refs_in_entries.
    #[test]
    fn test_entry_with_two_images_both_resolved_in_print() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2025-01-01");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        // HTML with two different images embedded as data URLs (simulates editor save)
        let b1 = tiny_png_base64();
        let b2 = tiny_png_base64_other();
        let html = format!(
            r#"<p>Text</p><img src="data:image/png;base64,{}" alt=""><img src="data:image/png;base64,{}" alt="">"#,
            b1, b2
        );
        update_entry_with_images(&db, id, "T", &html, None).unwrap();

        // entry_images must have 2 rows
        let link_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM entry_images WHERE entry_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(link_count, 2, "both images must be linked in entry_images");

        // resolve_image_refs_in_entries must replace both refs with data URLs
        let saved = get_entry_by_id(&db, id).unwrap().unwrap();
        assert!(
            saved.text.contains("image-id://"),
            "saved text must use image-id:// refs before resolution"
        );
        let resolved_entries =
            crate::db::queries::images::resolve_image_refs_in_entries(&db, vec![saved]).unwrap();
        let resolved_text = &resolved_entries[0].text;

        assert!(
            !resolved_text.contains("image-id://"),
            "after resolution, no image-id:// refs must remain: {}",
            resolved_text
        );
        let data_url_count = resolved_text.matches("data:image/png;base64,").count();
        assert_eq!(
            data_url_count, 2,
            "both images must be resolved to data URLs; resolved HTML: {}",
            resolved_text
        );
    }

    /// Two images wrapped in <figure class="image-container"> (TipTap AlignableImage format)
    /// must both resolve correctly after being stored and retrieved.
    #[test]
    fn test_two_figure_wrapped_images_both_resolved() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();

        let entry = create_test_entry("2025-02-01");
        insert_entry(&db, &entry).unwrap();
        let id = db.conn().last_insert_rowid();

        let b1 = tiny_png_base64();
        let b2 = tiny_png_base64_other();
        // AlignableImage wraps each <img> in <figure class="image-container">
        let html = format!(
            r#"<p>Text</p><figure class="image-container" style="text-align: left;"><img src="data:image/png;base64,{}" alt=""></figure><figure class="image-container"><img src="data:image/png;base64,{}" alt=""></figure>"#,
            b1, b2
        );
        update_entry_with_images(&db, id, "T", &html, None).unwrap();

        let link_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM entry_images WHERE entry_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            link_count, 2,
            "both figure-wrapped images must be linked in entry_images"
        );

        let saved = get_entry_by_id(&db, id).unwrap().unwrap();
        let resolved =
            crate::db::queries::images::resolve_image_refs_in_entries(&db, vec![saved]).unwrap();
        let text = &resolved[0].text;

        assert!(
            !text.contains("image-id://"),
            "no image-id:// refs must remain after resolution"
        );
        assert_eq!(
            text.matches("data:image/png;base64,").count(),
            2,
            "both images must be resolved to data URLs"
        );
    }
}
