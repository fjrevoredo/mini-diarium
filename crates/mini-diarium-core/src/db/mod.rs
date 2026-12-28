pub(crate) mod peek;
pub(crate) mod queries;
pub(crate) mod schema;

// ── Curated public façade (the API contract — see crates/mini-diarium-core/API.md) ──
//
// The `queries` and `schema` sub-modules are sealed to the crate; consumers reach the
// database layer only through the names re-exported here at the `db` root.

pub use schema::{
    create_database, create_database_auto, open_database, open_database_auto,
    open_database_with_keypair, DatabaseConnection, SCHEMA_VERSION,
};

// Locked-journal metadata — the one `db` read that needs no handle and no key.
pub use peek::{peek_auth_slot_types, AuthSlotPeek, JournalPeek};

// Grouped by concern to mirror API.md; `rustfmt::skip` keeps the grouping (rustfmt would
// otherwise flatten it into one alphabetical list).
#[rustfmt::skip]
pub use queries::{
    // Types
    DiaryEntry, EntryMetadata, TimelineRow, Tag,
    ImageData, ImageSummary, ImageSummaryPage, ImageSummarySort,
    AttachmentSummary,
    WordCountRecalculationResult,
    // Entry CRUD
    count_words, delete_entry_by_id, get_all_entries, get_all_entry_dates, get_entries_by_date,
    get_entries_for_timeline, get_filtered_entries, get_entry_by_id, get_locked_entry_dates,
    insert_entry_with_images, is_entry_locked, recalculate_all_word_counts, set_entry_locked,
    update_entry_with_images, save_editor_entry, SaveOutcome, delete_blank_entry,
    EntryFilter, ERR_NO_ENTRIES_MATCH, ERR_ENTRY_LOCKED, ERR_KEY_REPLACED_ELSEWHERE,
    // Entry-empty rule
    entry_is_empty, is_blank_entry_text,
    // Tags
    add_tag_to_entry, create_tag, delete_tag, get_all_tags, get_entry_dates_by_tag,
    get_tags_for_entry, get_tags_names_map, remove_tag_from_entry, rename_tag,
    // Daily headings
    get_daily_headings, set_daily_headings, MAX_DAILY_HEADINGS, MAX_DAILY_HEADING_CHARS,
    // Images
    get_image_by_id, get_images_for_entry, list_image_summaries_filtered,
    resolve_image_refs_in_entries, strip_image_id_refs,
    // Attachments
    add_attachment_to_entry, entry_has_attachments, get_attachments_map, list_entry_attachments,
    read_attachment_bytes, remove_attachment_from_entry, strip_attachment_refs,
    DEFAULT_ATTACHMENT_MIME, MAX_STORED_BLOB_BYTES,
    // Auth slots
    count_auth_slots, delete_auth_slot, get_auth_slot_type, get_keypair_slot_by_pubkey,
    get_password_slot, insert_auth_slot, list_auth_slots, update_auth_slot_wrapped_key,
    update_slot_last_used,
    // db_settings wrappers (operate on &DatabaseConnection)
    delete_db_setting, get_db_setting, set_db_setting, set_require_all_auth_policy,
    verify_require_all_auth, write_require_all_auth_mac,
    // Schema / engine / entry-stats introspection
    get_entry_date_word_counts, read_content_counts, read_engine_versions, read_schema_version,
    ContentCounts,
    // Custom fonts
    custom_font_has_weight, delete_custom_font_family, get_custom_font_weight_data,
    list_custom_font_rows, upsert_custom_font,
};

// Raw entry-row primitives, exported for test fixtures and benches only. They skip the entry
// lock and the image links, so production code must use `insert_entry_with_images` /
// `update_entry_with_images` instead; the cfg keeps them out of the default build (same gate
// as `DatabaseConnection::from_parts`). Only a non-test build (`cargo build --workspace`)
// enforces this: test and bench builds unify `test-support` into core.
#[cfg(any(test, feature = "test-support"))]
pub use queries::{insert_entry, update_entry};

/// Fresh encrypted journal for tests that do not exercise password authentication.
/// Use the real local-key creation path so each fixture has its own master key,
/// schema, auth slot and session, without deriving a password key for every test.
#[cfg(any(test, feature = "test-support"))]
pub fn test_journal() -> DatabaseConnection {
    create_database_auto(":memory:", &rand::random()).unwrap()
}

#[cfg(any(test, feature = "test-support"))]
pub use schema::test_password_journal;

/// Reopen test journals within this process. Each journal still has its own salt and master key.
#[cfg(any(test, feature = "test-support"))]
pub fn fixture_password() -> String {
    static PASSWORD: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("{:032x}", rand::random::<u128>()));
    PASSWORD.clone()
}
