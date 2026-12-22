//! Tests of the official import script `docs/user-plugins/toolittle-tagebuch-rtf.rhai`.
//!
//! The scripts run through [`load_plugins`], so they use the real sandbox limits.

use super::load_plugins;
use crate::db::DiaryEntry;
use crate::plugin::PluginRegistry;

const SCRIPT: &str = include_str!("../../../../../docs/user-plugins/toolittle-tagebuch-rtf.rhai");
/// Invented diary text in the layout of an export that was saved with Word.
const FIXTURE: &str = include_str!("../../../test-fixtures/toolittle-tagebuch.rtf");

const PLUGIN_ID: &str = "rhai:toolittle-tagebuch-rtf";

fn import(rtf: &str) -> Result<Vec<DiaryEntry>, String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("toolittle-tagebuch-rtf.rhai"), SCRIPT).unwrap();
    let mut registry = PluginRegistry::new();
    load_plugins(dir.path(), &mut registry);
    registry.find_importer(PLUGIN_ID).unwrap().parse(rtf)
}

/// A document in the short form that simple RTF writers use, without the codes of Word.
fn document(body: &str) -> String {
    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl{{\\f0 Tahoma;}}}}\
         {{\\colortbl ;\\red0\\green0\\blue0;\\red0\\green0\\blue255;}}\r\n{body}}}\r\n\0"
    )
}

fn heading(date: &str) -> String {
    format!("\\ul\\cf2 {date}\\ulnone\\cf1\\par\r\n")
}

/// The HTML of a document with one entry and this body.
fn body_html(body: &str) -> String {
    let rtf = document(&(heading("Mittwoch, 23. Dezember 2026") + body));
    let mut entries = import(&rtf).unwrap();
    assert_eq!(entries.len(), 1);
    entries.remove(0).text
}

#[test]
fn the_script_is_listed_as_an_rtf_importer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("toolittle-tagebuch-rtf.rhai"), SCRIPT).unwrap();
    let mut registry = PluginRegistry::new();
    load_plugins(dir.path(), &mut registry);

    let importers = registry.list_importers();
    assert_eq!(importers.len(), 1);
    assert_eq!(importers[0].name, "toolittle Tagebuch (RTF)");
    assert_eq!(importers[0].file_extensions, ["rtf"]);
}

#[test]
fn a_word_export_keeps_entries_dates_sections_and_text() {
    let entries = import(FIXTURE).unwrap();

    let dates: Vec<_> = entries.iter().map(|e| e.date.as_str()).collect();
    // Two entries of one day stay two entries.
    assert_eq!(dates, ["2026-02-27", "2026-02-27", "2026-03-01"]);
    assert!(entries.iter().all(|e| e.title.is_empty()));

    // The mood and weather icons leave no trace.
    assert_eq!(
        entries[0].text,
        "<h2>Privates</h2><p>Spaziergang im Park.</p><p></p>\
         <p>Café mit „Grüßen“ für 3 €</p><h2>Berufliches</h2><h2>Gesundheit</h2>"
    );
    assert_eq!(
        entries[1].text,
        "<h2>Privates</h2><p>Ein <strong>fetter</strong> und <em>kursiver</em> Text mit ☃.</p>\
         <h2>Berufliches</h2><p>Preis &lt; 5 &amp; Pfad C:\\Temp {x}</p><h2>Gesundheit</h2>"
    );
    // A photo leaves a visible note.
    assert_eq!(
        entries[2].text,
        "<h2>Privates</h2><h2>Berufliches</h2><p>Foto vom Projekt: [Bild nicht importiert]</p>\
         <h2>Gesundheit</h2><p>Laufen, 5 km</p>"
    );
}

#[test]
fn line_endings_do_not_change_the_result() {
    let lf = import(FIXTURE).unwrap();
    let crlf = import(&FIXTURE.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    let texts = |entries: Vec<DiaryEntry>| entries.into_iter().map(|e| e.text).collect::<Vec<_>>();
    assert_eq!(texts(lf), texts(crlf));
}

#[test]
fn control_word_ends_are_not_mixed_with_text() {
    // A space after \'xx is text; a space, a line break or a sign ends a control word.
    assert_eq!(
        body_html("B\\'fc ro\\par\nneu\\b0, alt\\par B\\'fc ro\\f0 , Haus\\par"),
        "<p>Bü ro</p><p>neu, alt</p><p>Bü ro, Haus</p>"
    );
    // A backslash before a line break is a paragraph.
    assert_eq!(body_html("eins\\\r\nzwei\\par"), "<p>eins</p><p>zwei</p>");
    assert_eq!(body_html("eins\\line zwei\\par"), "<p>eins<br>zwei</p>");
}

#[test]
fn windows_1252_and_unicode_characters_are_decoded() {
    assert_eq!(
        body_html("\\'80\\'84\\'93\\'96\\'8a\\'9f \\'c4\\'d6\\'dc\\'df\\'ff\\~\\'3c\\'26\\par"),
        "<p>€„“–ŠŸ ÄÖÜßÿ\u{a0}&lt;&amp;</p>"
    );
    // The fallback characters are dropped: one by default, none after \uc0.
    assert_eq!(
        body_html("\\u8249<\\u8250\\'3e {\\uc0\\u960}x \\u-10179?\\u-8704?.\\par"),
        "<p>‹› πx \u{1f600}.</p>"
    );
}

#[test]
fn basic_formatting_is_kept() {
    assert_eq!(
        body_html("a \\b b\\i c\\b0 d\\i0  {\\ul e}{\\strike f}\\par"),
        "<p>a <strong>b</strong><strong><em>c</em></strong><em>d</em> <u>e</u><s>f</s></p>"
    );
}

#[test]
fn a_date_in_the_text_does_not_start_an_entry() {
    let text = "Donnerstag, 24. Dezember 2026";
    assert_eq!(
        body_html(&format!("{text}\\par \\ul {text}\\ulnone\\par")),
        format!("<p>{text}</p><p><u>{text}</u></p>")
    );
}

#[test]
fn blank_lines_inside_a_section_are_kept_and_around_it_dropped() {
    assert_eq!(
        body_html("\\par\\par eins\\par\\par\\par zwei\\par\\par\\cf2 Privates\\cf1\\par\\par drei\\par\\par"),
        "<p>eins</p><p></p><p></p><p>zwei</p><h2>Privates</h2><p>drei</p>"
    );
}

#[test]
fn an_entry_without_text_keeps_its_day() {
    assert_eq!(body_html("\\par\\par"), "<p></p>");
}

#[test]
fn unsupported_and_damaged_files_are_refused() {
    let day = heading("Mittwoch, 23. Dezember 2026");
    let valid = document(&(day.clone() + "Text\\par"));
    assert!(import(&valid).is_ok());

    let truncated = &FIXTURE[..FIXTURE.len() / 2];
    let cases = [
        (
            "not an RTF document",
            "Mittwoch, 23. Dezember 2026".to_string(),
        ),
        ("not an RTF document", String::new()),
        ("No date heading", document("")),
        (
            "text before the first date",
            document("Wednesday, December 23, 2026\\par Text\\par"),
        ),
        (
            "text before the first date",
            document(&format!("Vorwort\\par {day}")),
        ),
        ("damaged", truncated.to_string()),
        ("damaged", format!("{valid}}}")),
        ("damaged", document(&format!("{day}\\'zz\\par"))),
        ("encoding", valid.replace("ansicpg1252", "ansicpg1250")),
        ("encoding", valid.replace("\\ansi\\ansicpg1252", "\\mac")),
        (
            "binary data",
            document(&format!("{day}{{\\pict\\bin3 abc}}")),
        ),
        // Wrong weekday, impossible day, unknown month.
        (
            "at the start is not valid",
            document(&heading("Montag, 23. Dezember 2026")),
        ),
        (
            "after the entry of 2026-12-23 is not valid",
            document(&format!(
                "{day}Text\\par {}",
                heading("Montag, 30. Februar 2026")
            )),
        ),
        (
            "at the start is not valid",
            document(&heading("Mittwoch, 23. December 2026")),
        ),
    ];
    for (expected, rtf) in cases {
        let error = import(&rtf)
            .err()
            .unwrap_or_else(|| panic!("accepted: {expected}"));
        assert!(
            error.contains(expected),
            "expected '{expected}' in: {error}"
        );
        // The dialog hides messages with a slash or backslash behind a general text.
        assert!(
            !error.contains(['/', '\\', '\n']),
            "not shown to the user: {error}"
        );
    }
}

/// The operation limit of the sandbox bounds the length of an export. The documentation
/// promises three months of daily entries in the form that Word saves.
#[test]
fn a_quarter_of_daily_entries_fits_the_operation_limit() {
    let start = FIXTURE.find("{\\rtlch").unwrap();
    let end = FIXTURE.find("{\\*\\themedata").unwrap();
    let rtf = format!(
        "{}{}{}",
        &FIXTURE[..start],
        FIXTURE[start..end].repeat(31),
        &FIXTURE[end..]
    );
    assert_eq!(import(&rtf).unwrap().len(), 93);
}
