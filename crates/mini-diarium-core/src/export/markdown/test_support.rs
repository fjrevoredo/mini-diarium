//! Shared test fixtures for the `markdown` submodules. Compiled only under `cfg(test)`.

use super::{markdown_of, render_inline, AssetLinks, AttachmentAsset, TITLE};
use crate::db::queries::DiaryEntry;
use crate::export::test_support::export_entries;
use crate::export::AttachmentsMap;
use std::collections::HashMap;

/// A canonical single-entry fixture (id 1) used across the markdown writer tests.
pub fn create_test_entry(date: &str, title: &str, text: &str) -> DiaryEntry {
    DiaryEntry {
        id: 1,
        date: date.to_string(),
        title: title.to_string(),
        text: text.to_string(),
        word_count: crate::db::queries::count_words(text),
        date_created: "2024-01-01T12:00:00Z".to_string(),
        date_updated: "2024-01-01T12:00:00Z".to_string(),
        metadata: None,
        locked: false,
    }
}

/// [`create_test_entry`] with an explicit id — needed by the tag-lookup tests,
/// which key the tag map by entry id.
pub fn entry_with_id(id: i64, date: &str, title: &str, text: &str) -> DiaryEntry {
    DiaryEntry {
        id,
        ..create_test_entry(date, title, text)
    }
}

pub fn empty_tags() -> HashMap<i64, Vec<String>> {
    HashMap::new()
}

/// Minimal valid 1×1 white PNG encoded as base64 (67 bytes)
pub const TINY_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/5+hHgAHggJ/PchI6QAAAABJRU5ErkJggg==";

/// An `<img>` tag embedding [`TINY_PNG_B64`] as a data URI.
pub fn tiny_png_img_tag() -> String {
    format!(
        r#"<img src="data:image/png;base64,{}" alt="">"#,
        TINY_PNG_B64
    )
}

type Tags = HashMap<i64, Vec<String>>;
type Picture = (String, Vec<u8>);

/// The text of [`super::export_with_assets`], its pictures and its attachment files.
pub fn markdown_with_assets(
    entries: Vec<DiaryEntry>,
    tags: &Tags,
    attachments: &AttachmentsMap,
) -> (String, Vec<Picture>, Vec<AttachmentAsset>) {
    let mut render = AssetLinks::default();
    let (mut text, mut pictures, mut files) = (TITLE.to_string(), vec![], vec![]);
    for item in export_entries(entries, tags, attachments) {
        let entry = render.render(&item);
        text += &markdown_of(&item, &entry.text);
        pictures.extend(entry.pictures);
        files.extend(entry.attachments);
    }
    (text, pictures, files)
}

/// The text of [`super::export_inline`].
pub fn markdown_inline(
    entries: Vec<DiaryEntry>,
    tags: &Tags,
    attachments: &AttachmentsMap,
) -> String {
    let mut pictures = 0;
    let items = export_entries(entries, tags, attachments).into_iter();
    let texts = items.map(|item| markdown_of(&item, &render_inline(&item, &mut pictures)));
    format!("{TITLE}{}", texts.collect::<String>())
}

/// Entries without pictures and attachments.
pub fn markdown_text(entries: Vec<DiaryEntry>, tags: &Tags) -> String {
    markdown_inline(entries, tags, &HashMap::new())
}
