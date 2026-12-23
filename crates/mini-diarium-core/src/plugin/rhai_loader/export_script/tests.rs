use super::*;
use crate::db::{create_database, insert_entry, DatabaseConnection};
use crate::disk::ERR_DISK_SPACE;
use crate::export::test_support::{
    entry, export_text, export_to_a_disk_that_fills, journal, OpenJournal,
};
use crate::export::{run_export, ExportRequest};
use crate::job::{JobControl, ERR_CANCELLED};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn plugin(source: &str) -> RhaiExportPlugin {
    RhaiExportPlugin {
        info: PluginInfo::default(),
        script: create_sandboxed_engine(|| None).compile(source).unwrap(),
    }
}

fn run(source: &str) -> Result<String, String> {
    export_text(&plugin(source), journal())
}

const TIMELINE: &str = r#"
fn line(e) {
    let font = if "font_family" in e { e.font_family + e.font_size } else { "" };
    `${e.date}|${e.title}|${e.word_count}|${e.date_created}|${e.date_updated}|${font}|`
        + html_to_markdown(e.text) + "\n"
}
fn format_entries(entries) {
    let out = "";
    for e in entries { out += line(e); }
    out
}"#;

#[test]
fn both_forms_give_the_same_text() {
    let old = run(TIMELINE).unwrap();
    let one_by_one = TIMELINE.replace(
        "fn format_entries(entries) {",
        r#"fn format_entries() {
    let e = next_entry();
    while e != () { write(line(e)); e = next_entry(); }
}
fn unused(entries) {"#,
    );
    assert_eq!(run(&one_by_one).unwrap(), old);
    assert_eq!(old.matches("2024-01-02T12:00:00Z").count(), 5);
    assert!(old.contains("|Georgia16.0|- one\n"), "{old}");
}

/// Scripts of users depend on these fields.
#[test]
fn the_list_has_the_fields_of_earlier_versions() {
    let keys = r#"
fn format_entries(entries) {
    let out = "";
    for e in entries { let names = e.keys(); names.sort(); for n in names { out += n + " "; } out += "\n"; }
    out
}"#;
    let text = run(keys).unwrap();
    let mut lines: Vec<_> = text.lines().collect();
    lines.sort_unstable();
    lines.dedup();
    assert_eq!(
        lines,
        [
            "date date_created date_updated font_family font_size text title word_count ",
            "date date_created date_updated text title word_count ",
        ]
    );
}

#[test]
fn next_entry_has_tags_and_attachments() {
    let source = r#"
fn details(a) {
    if a.keys().len() != 4 { throw "unexpected field"; }
    write(` [${a.id > 0} ${a.name} ${a.mime_type} ${a.byte_size}]`);
}
fn format_entries() {
    let e = next_entry();
    while e != () {
        write(e.title + ":");
        for tag in e.tags { write(" #" + tag); }
        for a in e.attachments { details(a); }
        write("\n");
        e = next_entry();
    }
}"#;
    let text = run(source).unwrap();
    assert_eq!(
        text,
        "Morning: #Alpha #work [true Report [v1].pdf application/pdf 10]\n\
         :\n\
         Evening: #Alpha\n\
         :\n\
         Quotes \" and \\ and é: #Alpha #work [true notes.txt text/plain 10] \
         [true clip.mp4 video/mp4 3000]\n"
    );
}

#[test]
fn the_form_without_a_parameter_runs_when_both_exist() {
    let source = r#"
fn format_entries() { write("new"); }
fn format_entries(entries) { "old" }"#;
    assert_eq!(run(source).unwrap(), "new");
}

#[test]
fn a_returned_text_is_refused_in_the_form_without_a_parameter() {
    for body in [r#"write("a"); "b""#, r#""b""#, r#""""#] {
        let error = run(&format!("fn format_entries() {{ {body} }}")).unwrap_err();
        assert!(error.contains("must not return a text"), "{error}");
    }
}

#[test]
fn another_value_than_a_text_is_refused_in_the_form_with_a_parameter() {
    let error = run("fn format_entries(entries) { 1 }").unwrap_err();
    assert!(error.contains("must return a text"), "{error}");
}

#[test]
fn the_functions_of_the_new_form_do_not_exist_in_the_old_form() {
    for call in ["next_entry()", r#"write("a")"#] {
        let error = run(&format!("fn format_entries(entries) {{ {call}; \"\" }}")).unwrap_err();
        assert!(error.contains("Function not found"), "{error}");
    }
}

#[test]
fn an_error_of_fenmark_ends_the_script_also_inside_try() {
    let functions = r#"
fn bad() { write(1); }
fn in_map() { [1].map(|x| bad()); }
fn in_sort() { let a = [2, 1]; a.sort(|x, y| { bad(); 0 }); }"#;
    for call in [
        "bad()",
        "in_map()",
        "in_sort()",
        "write(())",
        "write(next_entry())",
    ] {
        let source = format!(
            r#"{functions}
fn format_entries() {{
    try {{ {call}; }} catch {{ }}
    write("after");
}}"#
        );
        let error = run(&source).unwrap_err();
        assert!(error.contains("It must be a text"), "{call}: {error}");
    }
}

#[test]
fn an_error_of_the_script_is_reported() {
    let error = run(r#"fn format_entries() { write("a"); throw "own"; }"#).unwrap_err();
    assert!(error.contains("own"), "{error}");
}

fn journal_with_texts(count: usize, bytes: usize) -> DatabaseConnection {
    let db = create_database(":memory:", "test".to_string()).unwrap();
    let text = "x".repeat(bytes);
    for _ in 0..count {
        insert_entry(&db, &entry("2024-01-01", "", &text)).unwrap();
    }
    db
}

#[test]
fn the_list_has_a_size_limit_and_single_entries_have_none_together() {
    const ONE: usize = MAX_LIST_BYTES / 3;
    let old = r#"fn format_entries(entries) { throw "must not run"; }"#;
    let error = export_text(&plugin(old), journal_with_texts(4, ONE)).unwrap_err();
    assert!(error.contains("too large for this plugin"), "{error}");

    let new = r#"
fn format_entries() {
    let e = next_entry();
    while e != () { write(e.text); e = next_entry(); }
}"#;
    let text = export_text(&plugin(new), journal_with_texts(4, ONE)).unwrap();
    assert_eq!(text.len(), 4 * ONE);
}

#[test]
fn one_entry_over_the_limit_of_a_value_cannot_be_skipped() {
    let source = r#"
fn format_entries() {
    let e = 1;
    while e != () { try { e = next_entry(); } catch { } }
}"#;
    let db = journal_with_texts(1, MAX_ENTRY_BYTES + 1);
    let error = export_text(&plugin(source), db).unwrap_err();
    assert!(error.contains("An entry is too large"), "{error}");
}

#[test]
fn an_endless_script_ends_with_a_cancel() {
    for body in [
        r#"loop { write("abcdefgh"); }"#,
        "loop { }",
        "let a = [2, 1]; a.sort(|x, y| { loop { } 0 });",
    ] {
        for parameter in ["", "entries"] {
            if body.contains("write") && !parameter.is_empty() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("export");
            let request = ExportRequest {
                file: &file,
                date_from: None,
                date_to: None,
            };
            let job = Arc::new(JobControl::default());
            let start = Instant::now();
            let result = std::thread::scope(|scope| {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(100));
                    job.cancel();
                });
                let plugin = plugin(&format!("fn format_entries({parameter}) {{ {body} }}"));
                let journal = OpenJournal::new(journal());
                run_export(&plugin, &request, journal, Arc::clone(&job))
            });
            assert_eq!(result.unwrap_err(), ERR_CANCELLED, "{body}");
            assert!(start.elapsed() < Duration::from_secs(20));
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }
}

#[test]
fn an_endless_script_ends_at_the_disk_reserve() {
    let source = r#"
fn format_entries() {
    let text = "x";
    text.pad(500000, "x");
    loop { try { write(text); } catch { } }
}"#;
    let dir = tempfile::tempdir().unwrap();
    let result =
        export_to_a_disk_that_fills(&plugin(source), &dir.path().join("export"), journal());
    assert_eq!(result.unwrap_err(), ERR_DISK_SPACE);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
