//! Tests of the official import script `docs/user-plugins/toolittle-tagebuch-rtf.rhai`.
//!
//! The scripts run through [`load_plugins`], so they use the real sandbox limits.

use super::load_plugins;
use crate::db::DiaryEntry;
use crate::import::{collect_entries, ImportReader};
use crate::plugin::PluginRegistry;

const SCRIPT: &str = include_str!("../../../../../docs/user-plugins/toolittle-tagebuch-rtf.rhai");
/// Invented diary text in the layout of a real export.
const FIXTURE: &str = include_str!("../../../test-fixtures/toolittle-tagebuch.rtf");

const PLUGIN_ID: &str = "rhai:toolittle-tagebuch-rtf";

fn import(rtf: &str) -> Result<Vec<DiaryEntry>, String> {
    import_with(SCRIPT, rtf)
}

fn import_with(script: &str, rtf: &str) -> Result<Vec<DiaryEntry>, String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("toolittle-tagebuch-rtf.rhai"), script).unwrap();
    let mut registry = PluginRegistry::new();
    load_plugins(dir.path(), "0.11.0", &mut registry);
    let plugin = registry.find_importer(PLUGIN_ID).unwrap();
    collect_entries(plugin.as_ref(), ImportReader::from_bytes(rtf))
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
    load_plugins(dir.path(), "0.11.0", &mut registry);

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
        "<p>€„“–ŠŸ ÄÖÜßÿ&nbsp;&lt;&amp;</p>"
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

/// Invented export: one entry a day from 1 January 2017, each with `blocks` paragraphs per
/// section and two icons. The text of each paragraph is unique.
fn long_export(days: u32, blocks: u32) -> (String, Vec<(String, u32)>) {
    use chrono::Datelike;
    const RUN: &str = "{\\rtlch\\fcs1 \\af44 \\ltrch\\fcs0 \\f44";
    const LOCH: &str = "\\hich\\af44\\dbch\\af31505\\loch\\f44";
    let weekdays = [
        "Sonntag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
    ];
    let months = [
        "Januar",
        "Februar",
        "M\\'e4rz",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let start = FIXTURE.find("{\\rtlch").unwrap();
    let end = FIXTURE.find("{\\*\\themedata").unwrap();
    let mut rtf = FIXTURE[..start].to_string();
    let mut expected = Vec::new();
    let first = chrono::NaiveDate::from_ymd_opt(2017, 1, 1).unwrap();
    for n in 0..days {
        let day = first + chrono::Days::new(n.into());
        let id = format!("\\kerning0\\insrsid{}", 1_000_000 + n);
        rtf += &format!(
            "{RUN}\\ul\\cf2{id} {LOCH} {}, {}. {} {}\r\n\\par }}{RUN}\\fs16{id} \r\n\\par ",
            weekdays[day.weekday().num_days_from_sunday() as usize],
            day.day(),
            months[day.month0() as usize],
            day.year()
        );
        for icon in 0..2 {
            rtf += &format!(
                "{{\\pict{{\\*\\picprop\\shplid{}{{\\sp{{\\sn shapeType}}{{\\sv 75}}}}}}\\picw847\\pich847\\picwgoal480\\pichgoal480\\wmetafile8\r\n{}}}",
                1025 + n * 2 + icon,
                "0100090000034400\r\n".repeat(400)
            );
        }
        rtf += "\r\n\\par }";
        for section in ["Privates", "Berufliches", "Gesundheit"] {
            rtf += &format!("{RUN}\\cf2{id} {LOCH} {section}\r\n\\par }}{RUN}\\cf1{id} ");
            for block in 0..blocks {
                rtf += &format!(
                    "{LOCH} Marke-{n}-{section}-{block} Sch\\'f6ner {{\\b Tag}} mit Caf\\'e9, \\'84Gr\\'fc\\'dfen\\'93 und etwas l\\'e4ngerem Text, damit es echt aussieht.\r\n\\par \r\n\\par "
                );
            }
            rtf += "}";
        }
        rtf += "\r\n";
        expected.push((day.format("%Y-%m-%d").to_string(), n));
    }
    rtf += &FIXTURE[end..];
    (rtf, expected)
}

fn assert_long_export(entries: &[DiaryEntry], expected: &[(String, u32)], blocks: u32) {
    assert_eq!(entries.len(), expected.len());
    for (entry, (date, n)) in entries.iter().zip(expected) {
        assert_eq!(&entry.date, date);
        let mut html = String::new();
        for section in ["Privates", "Berufliches", "Gesundheit"] {
            html += &format!("<h2>{section}</h2>");
            for block in 0..blocks {
                if block > 0 {
                    html += "<p></p>";
                }
                html += &format!(
                    "<p>Marke-{n}-{section}-{block} Schöner <strong>Tag</strong> mit Café, „Grüßen“ und etwas längerem Text, damit es echt aussieht.</p>"
                );
            }
        }
        assert_eq!(entry.text, html, "{date}");
    }
}

/// The script reads the file in parts, so a part can end at any character.
#[test]
fn the_result_does_not_depend_on_where_a_part_ends() {
    let step: usize = std::env::var("PART_STEP").map_or(23, |step| step.parse().unwrap());
    let texts = |entries: Vec<DiaryEntry>| -> Vec<_> {
        entries.into_iter().map(|e| (e.date, e.text)).collect()
    };
    let short = document(
        &(heading("Mittwoch, 23. Dezember 2026")
            + "a\\\\\\{b\\\\\\\\\\}{\\b x}\\u8249<{\\uc0\\u960}x \\u-10179?\\u-8704?\\'fc ro\\\r\n<&>{\\i y}\\par"),
    );
    for rtf in [FIXTURE, &short] {
        let whole = texts(import(rtf).unwrap());
        for size in (80..400).step_by(step) {
            let script = SCRIPT.replace(
                "fn part_size() { 200_000 }",
                &format!("fn part_size() {{ {size} }}"),
            );
            assert_ne!(script, SCRIPT);
            assert_eq!(texts(import_with(&script, rtf).unwrap()), whole, "{size}");
        }
    }
}

/// Fenmark 0.10.1 stopped a script after 1,000,000 operations, which was about 50 days.
#[test]
fn an_export_of_100_days_is_complete() {
    let (rtf, expected) = long_export(100, 2);
    assert_long_export(&import(&rtf).unwrap(), &expected, 2);
}

#[test]
#[ignore = "measurement, run with --release"]
fn measure_long_exports() {
    let days: u32 = std::env::var("DAYS").unwrap().parse().unwrap();
    let blocks: u32 = std::env::var("BLOCKS").unwrap().parse().unwrap();
    let (rtf, expected) = long_export(days, blocks);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("toolittle-tagebuch-rtf.rhai"), SCRIPT).unwrap();
    let mut registry = PluginRegistry::new();
    load_plugins(dir.path(), "0.11.0", &mut registry);
    let file = dir.path().join("export.rtf");
    std::fs::write(&file, &rtf).unwrap();
    let db = crate::db::create_database(
        dir.path().join("test.db").to_str().unwrap(),
        "test".to_string(),
    )
    .unwrap();
    let start = std::time::Instant::now();
    let run = crate::import::ImportRun::start(
        registry.find_importer(PLUGIN_ID).unwrap(),
        &file,
        Default::default(),
    )
    .unwrap();
    let result = run.store(&db, crate::import::Unreadable::Refuse);
    println!(
        "RESULT days={days} blocks={blocks} mb={:.1} secs={:.1} {:?}",
        rtf.len() as f64 / 1e6,
        start.elapsed().as_secs_f64(),
        result.as_ref().map(|r| r.entries_imported)
    );
    result.unwrap();
    let mut stored = crate::db::get_all_entries(&db).unwrap();
    stored.sort_by(|a, b| a.date.cmp(&b.date));
    assert_long_export(&stored, &expected, blocks);
}
