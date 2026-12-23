// Import parsers + their serde structs are sealed to the crate (open-core M2 / TODO-0077):
// the only public path to them is the plugin registry (`plugin::register_all` wires the
// builtin importers). `ImportRun` is the only way to store what they read.
pub(crate) mod dayone;
pub(crate) mod dayone_txt;
pub(crate) mod jrnl;
mod json_stream;
pub(crate) mod minidiary;
mod pipeline;
mod reader;
mod sanitize;

use chrono::Datelike;

use crate::db::{count_words, strip_attachment_refs, strip_image_id_refs, DiaryEntry};

pub use pipeline::{EntrySink, ImportResult, ImportRun, SkippedPicture, Unreadable};
pub use reader::ImportReader;
pub(crate) use reader::MAX_READ_CHARS;

#[cfg(any(test, feature = "test-support"))]
pub use pipeline::collect_entries;

/// The longest text that a built-in parser reads as one piece. No larger entry can be stored.
/// Tests use a small limit, because reading the real one takes long in a debug build.
const MAX_TEXT_BYTES: usize = if cfg!(test) {
    1024 * 1024
} else {
    pipeline::MAX_ENTRY_BYTES
};

fn text_too_large() -> String {
    format!(
        "A text in the file is too large. Maximum supported size is {} MB. Nothing was imported.",
        MAX_TEXT_BYTES / 1_048_576
    )
}

/// An entry of an import file with the names of its tags.
///
/// The import creates missing tags. A tag of the journal with the same name is used again; upper
/// and lower case and spaces at the ends make no difference, as in the editor.
pub struct ImportedEntry {
    pub entry: DiaryEntry,
    pub tags: Vec<String>,
}

impl From<DiaryEntry> for ImportedEntry {
    /// An entry without tags.
    fn from(entry: DiaryEntry) -> Self {
        Self {
            entry,
            tags: Vec::new(),
        }
    }
}

/// The memory of a tag name. Without the `String` itself, a list of many short names would seem
/// to be small.
fn tag_bytes(name: &str) -> usize {
    std::mem::size_of::<String>() + name.len()
}

/// Takes one entry of a parser. An error ends the import.
pub(crate) type AddEntry<'a> = dyn FnMut(ImportedEntry) -> Result<(), String> + 'a;

/// A parser reads a file and gives each entry to its second parameter.
#[cfg(test)]
type Parser = fn(ImportReader, &mut AddEntry) -> Result<(), String>;

/// Runs a parser on a text and collects the entries as the parser gives them.
#[cfg(test)]
fn parse(parser: Parser, text: &str) -> Result<Vec<DiaryEntry>, String> {
    let mut entries = Vec::new();
    parser(ImportReader::from_bytes(text), &mut |item| {
        entries.push(item.entry);
        Ok(())
    })?;
    Ok(entries)
}

/// Checks and cleans one entry of an importer, built-in or plugin, before it is stored.
///
/// Fails when the date is not a real `YYYY-MM-DD` date. The message names the position only:
/// it reaches the log file, and the value comes from the imported content. The position does
/// not count blank entries that the importer left out.
fn prepare_entry(mut entry: DiaryEntry, position: usize) -> Result<DiaryEntry, String> {
    if !is_iso_date(&entry.date) {
        return Err(format!(
            "Entry {position} of the import has an invalid date. Dates must be real dates in the \
             format YYYY-MM-DD. Nothing was imported."
        ));
    }
    // Attachment and stored-image refs of a Mini Diarium JSON export hold ids of the
    // exporting journal; here the same id can name an unrelated file. Exported images
    // travel as `data:` URIs and are kept.
    let text = strip_image_id_refs(&strip_attachment_refs(&entry.text));
    entry.text = sanitize::sanitize_entry_html(&text);
    entry.word_count = count_words(&entry.text);
    Ok(entry)
}

#[cfg(test)]
fn prepare_entries(entries: Vec<DiaryEntry>) -> Result<Vec<DiaryEntry>, String> {
    let numbered = entries.into_iter().zip(1..);
    numbered.map(|(e, n)| prepare_entry(e, n)).collect()
}

/// Whether `date` is a real calendar date, written exactly as `YYYY-MM-DD`.
fn is_iso_date(date: &str) -> bool {
    // chrono also accepts `2024-1-5`, so compare with the canonical form. A year below 1000 is
    // a two-digit year with padding, and a year above 9999 has more than four digits.
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok_and(|d| {
        (1000..=9999).contains(&d.year()) && d.format("%Y-%m-%d").to_string() == date
    })
}

/// The longest title that is cut from an entry without a line break, in characters.
const MAX_CUT_TITLE_CHARS: usize = 100;

/// Splits the content of a Day One entry (JSON or TXT) into title and text.
///
/// The title ends at the first paragraph break, else at the first line break, else after
/// [`MAX_CUT_TITLE_CHARS`]. Shorter content is the title, with an empty text.
fn extract_title_and_text(content: &str) -> (String, String) {
    let content = content.trim();
    let (title, text) = content
        .split_once("\n\n")
        .or_else(|| content.split_once('\n'))
        .or_else(|| {
            // Cut between characters: a byte offset can be inside of an umlaut or an emoji.
            let (cut, _) = content.char_indices().nth(MAX_CUT_TITLE_CHARS)?;
            Some(content.split_at(cut))
        })
        .unwrap_or((content, ""));
    (title.trim().to_string(), text.trim().to_string())
}

/// Turns the plain text of an import file into entry HTML, so that `<name@example.com>` or
/// `a<b` stays text and is not read as a tag.
fn escape_plain_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Import → image-normalization round-trip tests.
#[cfg(test)]
mod roundtrip_tests {
    use crate::db::{
        count_words, create_database, get_all_entries, insert_entry_with_images,
        resolve_image_refs_in_entries, DatabaseConnection, DiaryEntry,
    };

    const TINY_PNG_B64: &str =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn entry(date: &str, title: &str, text: &str) -> DiaryEntry {
        let now = "2024-01-01T00:00:00Z".to_string();
        DiaryEntry {
            id: 0,
            date: date.to_string(),
            title: title.to_string(),
            text: text.to_string(),
            word_count: count_words(text),
            date_created: now.clone(),
            date_updated: now,
            metadata: None,
            locked: false,
        }
    }

    #[test]
    fn prepare_entries_refuses_the_whole_import_for_one_bad_date() {
        for date in [
            "",
            "2024-02-30",
            "2023-02-29",
            "2024-13-01",
            "2024-1-5",
            "24-01-05",
            "0024-01-05",
            "2024/01/05",
            "05-01-2024",
            " 2024-01-05",
            "2024-01-05T10:00:00Z",
            "+2024-01-05",
            "+10000-01-01",
            "secret words",
        ] {
            let entries = vec![entry("2024-02-29", "ok", "a"), entry(date, "bad", "b")];
            let error = super::prepare_entries(entries).expect_err(date);
            assert!(
                error.starts_with("Entry 2 of the import has an invalid date"),
                "{error}"
            );
            assert!(date.is_empty() || !error.contains(date), "{error}");
        }
    }

    #[test]
    fn day_one_imports_report_a_bad_date_by_position_only() {
        let json = r#"{"entries": [
            {"creationDate": "2024-01-05T10:00:00Z", "text": "a"},
            {"creationDate": "secret words", "text": "b"}
        ]}"#;
        let txt = "\tDate:\t05 January 2024\n\na\n\tDate:\tsecret words\n\nb\n";
        for parsed in [
            super::parse(super::dayone::read_dayone_json, json),
            super::parse(super::dayone_txt::read_dayone_txt, txt),
        ] {
            let error = parsed.and_then(super::prepare_entries).unwrap_err();
            assert!(
                error.starts_with("Entry 2 of the import has an invalid date"),
                "{error}"
            );
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn day_one_title_cut_never_splits_a_character() {
        for c in ["\u{e4}", "\u{65e5}", "\u{1f600}"] {
            let title = format!("{}{c}", "a".repeat(99));
            let json = serde_json::json!({
                "entries": [{"creationDate": "2024-01-05T10:00:00Z", "text": format!("{title}rest")}],
            });
            let txt = format!("\tDate:\t05 January 2024\n\n{title}rest\n");
            for parsed in [
                super::parse(super::dayone::read_dayone_json, &json.to_string()),
                super::parse(super::dayone_txt::read_dayone_txt, &txt),
            ] {
                let entries = parsed.unwrap();
                assert_eq!(entries[0].title, title);
                assert_eq!(entries[0].text, "rest");
            }
        }
        // 100 characters, but more than 100 bytes: nothing to cut.
        let short = "\u{e4}".repeat(100);
        assert_eq!(
            super::extract_title_and_text(&short),
            (short, String::new())
        );
    }

    #[test]
    fn prepare_entries_recounts_words_after_the_cleanup() {
        let text = "<style>p { color: red }</style><p>two words</p>";
        let entries = super::prepare_entries(vec![entry("2024-01-05", "t", text)]).unwrap();
        assert_eq!(entries[0].text, "<p>two words</p>");
        assert_eq!(entries[0].word_count, 2);
    }

    #[test]
    fn json_export_of_editor_formatting_survives_the_import() {
        let text = concat!(
            r##"<h2 dir="rtl">Day</h2><p style="text-align:center"><strong>a</strong> <em>b</em> "##,
            r##"<u>c</u> <s>d</s> <mark data-color="#faf594" style="background-color:#faf594">e</mark> "##,
            r##"<span style="color:#ff0000;font-size:18px">f</span> &amp; &lt;g&gt;</p>"##,
            r##"<ul><li><p>h</p></li></ul><blockquote><p>i</p></blockquote><hr>"##,
        );
        let exported = vec![entry("2024-01-05", "t", text)];
        let json = crate::export::json::json_of(
            exported,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        );
        let parsed = super::parse(super::minidiary::read_minidiary_json, &json.unwrap()).unwrap();
        assert_eq!(super::prepare_entries(parsed).unwrap()[0].text, text);
    }

    #[test]
    fn plain_text_formats_keep_text_that_looks_like_markup() {
        let body = "Mail <john@example.com> if a < b && b > c <script>x</script>";
        let escaped =
            "Mail &lt;john@example.com&gt; if a &lt; b &amp;&amp; b &gt; c &lt;script&gt;x&lt;/script&gt;";
        let dayone = serde_json::json!({
            "metadata": { "version": "1.0" },
            "entries": [{
                "creationDate": "2024-01-05T10:00:00Z", "modifiedDate": "2024-01-05T10:00:00Z",
                "timeZone": "UTC", "text": format!("Title\n\n{body}"),
            }],
        });
        let jrnl = serde_json::json!({
            "tags": {},
            "entries": [{
                "title": "Title", "body": body, "date": "2024-01-05", "time": "10:00",
                "tags": [], "starred": false,
            }],
        });
        let txt = format!("\tDate:\t05 January 2024\n\nTitle\n\n{body}\n");
        for (name, parsed) in [
            (
                "dayone",
                super::parse(super::dayone::read_dayone_json, &dayone.to_string()),
            ),
            (
                "jrnl",
                super::parse(super::jrnl::read_jrnl_json, &jrnl.to_string()),
            ),
            (
                "txt",
                super::parse(super::dayone_txt::read_dayone_txt, &txt),
            ),
        ] {
            let entries = super::prepare_entries(parsed.unwrap()).unwrap();
            assert_eq!(entries.len(), 1, "{name}");
            assert_eq!(entries[0].text.trim(), escaped, "{name}");
        }
    }

    /// The markup that the toolittle Tagebuch plugin script writes.
    #[test]
    fn markup_of_the_toolittle_script_survives_the_import() {
        let text = "<h2>10:30</h2><p>Gr\u{fc}\u{df}e &amp; <strong>a</strong><em>b</em><u>c</u><s>d</s><br>e</p><p></p>";
        let entries = super::prepare_entries(vec![entry("2024-01-05", "t", text)]).unwrap();
        assert_eq!(entries[0].text, text);
    }

    fn tiny_png_html() -> String {
        format!(
            r#"<p>Imported</p><img src="data:image/png;base64,{}" alt="">"#,
            TINY_PNG_B64
        )
    }

    fn image_row_count(db: &DatabaseConnection) -> i64 {
        db.conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap()
    }

    fn entry_image_link_count(db: &DatabaseConnection) -> i64 {
        db.conn()
            .query_row("SELECT COUNT(*) FROM entry_images", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn import_normalizes_legacy_data_url_images() {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        insert_entry_with_images(&db, &entry("2024-01-03", "Image entry", &tiny_png_html()))
            .unwrap();

        let imported = get_all_entries(&db).unwrap();
        assert_eq!(imported.len(), 1);
        assert!(imported[0].text.contains("image-id://"));
        assert!(!imported[0].text.contains("data:image"));
        assert_eq!(image_row_count(&db), 1);
        assert_eq!(entry_image_link_count(&db), 1);
    }

    #[test]
    fn import_preserves_entries_without_images() {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        let text = "<p>Plain imported text</p>";
        insert_entry_with_images(&db, &entry("2024-01-04", "Text entry", text)).unwrap();

        let imported = get_all_entries(&db).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].text, text);
        assert_eq!(image_row_count(&db), 0);
    }

    #[test]
    fn minidiary_json_round_trip_preserves_image_export_behavior() {
        let source_db = create_database(":memory:", "test".to_string()).unwrap();
        insert_entry_with_images(
            &source_db,
            &entry("2024-01-05", "Round trip", &tiny_png_html()),
        )
        .unwrap();

        let exported = get_all_entries(&source_db).unwrap();
        let exported = resolve_image_refs_in_entries(&source_db, exported).unwrap();
        let json = crate::export::json::json_of(
            exported,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
        .unwrap();

        let parsed = super::parse(super::minidiary::read_minidiary_json, &json).unwrap();

        let target_db = create_database(":memory:", "test".to_string()).unwrap();
        for e in parsed {
            insert_entry_with_images(&target_db, &e).unwrap();
        }

        let imported = get_all_entries(&target_db).unwrap();
        assert_eq!(imported.len(), 1);
        assert!(imported[0].text.contains("image-id://"));
        assert!(!imported[0].text.contains("data:image"));
        assert_eq!(image_row_count(&target_db), 1);

        let re_exported = resolve_image_refs_in_entries(&target_db, imported).unwrap();
        assert!(re_exported[0].text.contains("data:image/png;base64,"));
    }
}
