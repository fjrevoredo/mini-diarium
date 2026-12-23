//! Markdown export.
//!
//! The public writers live here; the conversion pipeline is split by responsibility:
//! [`convert`] (stage tables + driver), [`blocks`] (lists, code blocks, blockquotes),
//! [`links`] (`<a>` → `[label](url)`), and [`assets`] (embedded `<img>` data URIs).

use super::attachments::{markdown_metadata_only, markdown_with_asset_links, AttachmentAsset};
use super::run::{ExportEntry, ExportHandle};

mod assets;
mod blocks;
mod convert;
mod links;

#[cfg(test)]
mod test_support;

pub(crate) use convert::html_to_markdown;

use assets::{extract_and_replace_with_assets, inline_replace_images};

const TITLE: &str = "# Fenmark\n";

/// Exports to Markdown, with pictures and attachments as files in `assets/`.
///
/// Pictures become `![Image N](assets/image-N.ext)` and attachments
/// `[name](assets/attachment-N-name)`.
pub(crate) fn export_with_assets(handle: &ExportHandle) -> Result<(), String> {
    let mut render = AssetLinks::default();
    handle.write(TITLE)?;
    while let Some(item) = handle.next_entry()? {
        let files = render.render(&item);
        for (name, bytes) in &files.pictures {
            handle.add_asset(name, bytes)?;
        }
        for file in &files.attachments {
            handle.copy_attachment(item.entry.id, file.attachment_id, &file.filename)?;
        }
        handle.write(&markdown_of(&item, &files.text))?;
    }
    Ok(())
}

/// Exports to one Markdown file with the pictures as data URIs, which some editors show.
/// Attachments are listed with name and size, without their content.
pub(crate) fn export_inline(handle: &ExportHandle) -> Result<(), String> {
    let mut pictures = 0;
    handle.write(TITLE)?;
    while let Some(item) = handle.next_entry()? {
        let text = render_inline(&item, &mut pictures);
        handle.write(&markdown_of(&item, &text))?;
    }
    Ok(())
}

/// The headings, tags and text of one entry.
///
/// ```markdown
/// ## 2024-01-15
/// **The title of the only entry of that day**
/// Text
///
/// ## 2024-01-16
/// ### The title of the first of several entries
/// Text
///
/// ### Entry 2
/// Text of an entry without a title
/// ```
fn markdown_of(item: &ExportEntry, text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 256);
    let title = &item.entry.title;
    if item.day_position == 0 {
        output.push_str(&format!("\n## {}\n", item.entry.date));
    }
    if item.day_entries == 1 {
        if !title.is_empty() {
            output.push_str(&format!("**{title}**\n"));
        }
    } else if title.is_empty() {
        output.push_str(&format!("### Entry {}\n", item.day_position + 1));
    } else {
        output.push_str(&format!("### {title}\n"));
    }
    if !item.tags.is_empty() {
        output.push_str(&format!("*Tags: {}*\n", item.tags.join(", ")));
    }
    output.push_str(text);
    if !text.is_empty() && !text.ends_with('\n') {
        output.push('\n');
    }
    if item.day_position + 1 < item.day_entries {
        output.push('\n');
    }
    output
}

/// Appends an entry's `*Attachments:*` section (if any) after its converted text.
fn with_attachments_section(text: String, section: String) -> String {
    if section.is_empty() {
        return text;
    }
    if text.is_empty() {
        return section;
    }
    format!("{}\n\n{}", text.trim_end_matches('\n'), section)
}

/// Numbers the files of one export.
#[derive(Default)]
struct AssetLinks {
    pictures: usize,
    attachments: usize,
}

struct EntryWithFiles {
    text: String,
    pictures: Vec<(String, Vec<u8>)>,
    attachments: Vec<AttachmentAsset>,
}

impl AssetLinks {
    fn render(&mut self, item: &ExportEntry) -> EntryWithFiles {
        // Refs first: the converter strips unknown spans, so a ref left in place vanishes.
        let (html, section, attachments) =
            markdown_with_asset_links(&item.entry.text, &item.attachments, &mut self.attachments);
        let (html, pictures) = extract_and_replace_with_assets(&html, &mut self.pictures);
        EntryWithFiles {
            text: with_attachments_section(html_to_markdown(&html), section),
            pictures,
            attachments,
        }
    }
}

fn render_inline(item: &ExportEntry, pictures: &mut usize) -> String {
    let (html, section) = markdown_metadata_only(&item.entry.text, &item.attachments);
    let html = inline_replace_images(&html, pictures);
    with_attachments_section(html_to_markdown(&html), section)
}

#[cfg(test)]
mod tests {
    use super::test_support::{
        create_test_entry, empty_tags, entry_with_id, markdown_inline, markdown_text,
        markdown_with_assets,
    };
    use super::*;
    use crate::export::attachments::test_support::{empty_attachments, summary};
    use std::collections::HashMap;

    #[test]
    fn test_export_empty_list() {
        let result = markdown_text(vec![], &empty_tags());
        assert_eq!(result, "# Fenmark\n");
    }

    #[test]
    fn test_export_single_entry_plaintext() {
        let entries = vec![create_test_entry("2024-01-15", "My Entry", "Hello world")];

        let result = markdown_text(entries, &empty_tags());
        assert!(result.contains("# Fenmark"));
        assert!(result.contains("## 2024-01-15"));
        assert!(result.contains("**My Entry**"));
        assert!(result.contains("Hello world"));
    }

    #[test]
    fn test_export_multiple_entries_sorted() {
        let entries = vec![
            create_test_entry("2024-01-01", "First", "Content one"),
            create_test_entry("2024-01-02", "Second", "Content two"),
            create_test_entry("2024-01-03", "Third", "Content three"),
        ];

        let result = markdown_text(entries, &empty_tags());
        let first_pos = result.find("## 2024-01-01").unwrap();
        let second_pos = result.find("## 2024-01-02").unwrap();
        let third_pos = result.find("## 2024-01-03").unwrap();

        assert!(first_pos < second_pos);
        assert!(second_pos < third_pos);
    }

    #[test]
    fn test_export_entry_without_title() {
        let entries = vec![create_test_entry("2024-01-15", "", "Just text")];

        let result = markdown_text(entries, &empty_tags());
        assert!(result.contains("## 2024-01-15"));
        assert!(!result.contains("****")); // No empty bold
        assert!(result.contains("Just text"));
    }

    #[test]
    fn test_export_markdown_entry_with_tags_shows_tags_line() {
        let entries = vec![entry_with_id(1, "2024-01-15", "My Entry", "<p>Content</p>")];
        let tags = HashMap::from([(1i64, vec!["travel".to_string(), "work".to_string()])]);
        let result = markdown_text(entries, &tags);
        assert!(result.contains("*Tags: travel, work*"), "got: {}", result);
    }

    #[test]
    fn test_export_markdown_entry_without_tags_no_tags_line() {
        let entries = vec![entry_with_id(1, "2024-01-15", "My Entry", "<p>Content</p>")];
        let result = markdown_text(entries, &empty_tags());
        assert!(!result.contains("*Tags:"), "got: {}", result);
    }

    #[test]
    fn test_export_markdown_with_assets_includes_tags() {
        let entries = vec![entry_with_id(2, "2024-01-15", "Title", "<p>Hi</p>")];
        let tags = HashMap::from([(2i64, vec!["journal".to_string()])]);
        let (markdown, _, _) = markdown_with_assets(entries, &tags, &empty_attachments());
        assert!(markdown.contains("*Tags: journal*"), "got: {}", markdown);
    }

    #[test]
    fn test_export_markdown_with_assets_rewrites_attachment_refs_and_lists_files() {
        let entries = vec![entry_with_id(
            3,
            "2024-01-15",
            "Title",
            r#"<p>Read <span data-attachment-ref="11"></span> today.</p>"#,
        )];
        let attachments = HashMap::from([(
            3i64,
            vec![summary(11, "Report.pdf", 100), summary(12, "clip.mp4", 200)],
        )]);
        let (markdown, images, planned) =
            markdown_with_assets(entries, &empty_tags(), &attachments);

        assert!(images.is_empty());
        assert!(
            markdown.contains("Read [Report.pdf](assets/attachment-1-Report.pdf) today."),
            "got: {}",
            markdown
        );
        assert!(
            markdown.contains(
                "*Attachments:*\n- [Report.pdf](assets/attachment-1-Report.pdf)\n- [clip.mp4](assets/attachment-2-clip.mp4)"
            ),
            "got: {}",
            markdown
        );
        assert_eq!(
            planned,
            vec![
                AttachmentAsset {
                    attachment_id: 11,
                    filename: "attachment-1-Report.pdf".into()
                },
                AttachmentAsset {
                    attachment_id: 12,
                    filename: "attachment-2-clip.mp4".into()
                },
            ]
        );
    }

    #[test]
    fn test_export_markdown_inline_lists_attachment_metadata_only() {
        let entries = vec![entry_with_id(
            3,
            "2024-01-15",
            "",
            r#"<p><span data-attachment-ref="11"></span></p>"#,
        )];
        let attachments = HashMap::from([(3i64, vec![summary(11, "Report.pdf", 2048)])]);
        let markdown = markdown_inline(entries, &empty_tags(), &attachments);
        assert!(markdown.contains("📎 Report.pdf"), "got: {}", markdown);
        assert!(
            markdown.contains("- Report.pdf (2 KB)"),
            "got: {}",
            markdown
        );
        assert!(!markdown.contains("assets/"), "got: {}", markdown);
    }

    #[test]
    fn test_export_entries_markdown_with_link_round_trip() {
        let entries = vec![create_test_entry(
            "2024-01-15",
            "Title",
            r#"<p>See <a href="https://example.com">Visit site</a> please</p>"#,
        )];
        let result = markdown_text(entries, &empty_tags());
        assert!(
            result.contains("[Visit site](https://example.com)"),
            "expected link in exported markdown: {}",
            result
        );
        assert!(result.contains("**Title**"), "expected entry title");
    }
}
