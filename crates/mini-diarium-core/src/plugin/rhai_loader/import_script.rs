//! One run of an import script.
//!
//! `parse()` reads the file in parts and hands over one entry at a time, so the size of the file
//! has no limit. `parse(content)` gets the complete text and returns a list. If a script has
//! both, `parse()` runs, so one file can support older versions of Fenmark.

use super::runtime::{create_sandboxed_engine, end_script};
use super::validate::has_function;
use crate::db::queries::{DiaryEntry, EntryMetadata};
use crate::import::{EntrySink, ImportReader, ImportedEntry, MAX_READ_CHARS};
use crate::plugin::{ImportPlugin, PluginInfo, PluginKind};
use rhai::{Array, Dynamic, Engine, EvalAltResult, FuncArgs, Map, Scope, AST};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

pub(super) struct RhaiImportPlugin {
    pub(super) info: PluginInfo,
    pub(super) script: AST,
}

impl ImportPlugin for RhaiImportPlugin {
    fn info(&self) -> PluginInfo {
        self.info.clone()
    }

    fn import(&self, input: ImportReader, sink: EntrySink) -> Result<(), String> {
        let host = Arc::new(Host {
            sink,
            failed: OnceLock::new(),
        });
        let mut engine = create_sandboxed_engine({
            let host = Arc::clone(&host);
            move || host.stopped()
        });
        if !has_function(&self.script, PluginKind::Import.entry_point(), 0) {
            let returned = self.call(&engine, &host, (input.read_whole_text()?,))?;
            let entries = returned
                .try_cast::<Array>()
                .ok_or("Rhai script error: parse(content) must return a list")?;
            return entries.into_iter().enumerate().try_for_each(|(i, entry)| {
                let entry = to_entry(entry).map_err(|e| format!("Entry at index {i} {e}"))?;
                host.sink.add(entry)
            });
        }
        register_functions(&mut engine, input, &host);
        let returned = self.call(&engine, &host, ())?;
        if returned.is_array() {
            return Err(
                "Rhai script error: parse() without a parameter must not return a list. Give each \
                 entry to add_entry. Nothing was imported."
                    .to_string(),
            );
        }
        Ok(())
    }
}

impl RhaiImportPlugin {
    fn call(
        &self,
        engine: &Engine,
        host: &Host,
        arguments: impl FuncArgs,
    ) -> Result<Dynamic, String> {
        let name = PluginKind::Import.entry_point();
        let result = engine.call_fn(&mut Scope::new(), &self.script, name, arguments);
        // First, because the error of the script is then only a result of this one.
        if let Some(error) = host.failed.get() {
            return Err(error.clone());
        }
        host.sink.check()?;
        result.map_err(|e| format!("Rhai script error: {}", e))
    }
}

/// The side of Fenmark in one run.
struct Host {
    sink: EntrySink,
    /// The first error of a host function. `sort` of Rhai ignores errors of its callback, so the
    /// run must also stop at its next step.
    failed: OnceLock<String>,
}

impl Host {
    fn stopped(&self) -> Option<Dynamic> {
        (self.failed.get().is_some() || self.sink.check().is_err()).then_some(Dynamic::UNIT)
    }

    fn required<T>(&self, result: Result<T, String>) -> Result<T, Box<EvalAltResult>> {
        end_script(result.inspect_err(|error| {
            self.failed.get_or_init(|| error.clone());
        }))
    }
}

fn register_functions(engine: &mut Engine, input: ImportReader, host: &Arc<Host>) {
    let input = Arc::new(Mutex::new(input));
    // `()` is the end of the file. An empty line is an empty text.
    let text_or_unit = |text: Option<String>| text.map_or(Dynamic::UNIT, Dynamic::from);

    let (file, run) = (Arc::clone(&input), Arc::clone(host));
    engine.register_fn("read_line", move || {
        let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
        run.required(file.read_line().map(text_or_unit))
    });

    let (file, run) = (input, Arc::clone(host));
    engine.register_fn("read", move |count: i64| {
        let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
        let text = match usize::try_from(count) {
            Ok(count @ 1..=MAX_READ_CHARS) => file.read_chars(count).map(text_or_unit),
            _ => Err(format!(
                "The script called read({count}). The number must be from 1 to {MAX_READ_CHARS}. \
                 Nothing was imported."
            )),
        };
        run.required(text)
    });

    let run = Arc::clone(host);
    // `Dynamic`, because Rhai reports a wrong type as an error that `try` can catch.
    engine.register_fn("add_entry", move |entry: Dynamic| {
        let entry = to_entry(entry)
            .map_err(|e| format!("An entry of the script {e}. Nothing was imported."));
        run.required(entry.and_then(|entry| run.sink.add(entry)))
    });
}

/// Fails with the end of a sentence about the entry.
fn to_entry(value: Dynamic) -> Result<ImportedEntry, String> {
    let map = value.try_cast::<Map>().ok_or("is not a map")?;
    let text_of = |name: &str| map.get(name).and_then(|v| v.clone().into_string().ok());

    let date = text_of("date").ok_or("has no 'date' string field")?;
    let text = text_of("text").unwrap_or_default();
    let font_family = text_of("font_family");
    let font_size = map
        .get("font_size")
        .and_then(|v| v.clone().try_cast::<f64>());
    let metadata = (font_family.is_some() || font_size.is_some()).then_some(EntryMetadata {
        font_family,
        font_size,
    });
    let tags = tags_of(&map).ok_or("has a 'tags' field that is not a list of strings")?;
    let now = chrono::Utc::now().to_rfc3339();
    let entry = DiaryEntry {
        id: 0,
        word_count: crate::db::queries::count_words(&text),
        date_created: now.clone(),
        date_updated: now,
        date,
        title: text_of("title").unwrap_or_default(),
        text,
        metadata,
        locked: false,
    };
    Ok(ImportedEntry { entry, tags })
}

/// The tags of an entry map, or `None` for a value that is not a list of strings. No field and
/// `()`, the `null` of `parse_json`, mean no tags.
fn tags_of(map: &Map) -> Option<Vec<String>> {
    match map.get("tags") {
        Some(tags) if !tags.is_unit() => {
            let names = tags.clone().try_cast::<Array>()?.into_iter();
            names.map(|name| name.into_string().ok()).collect()
        }
        _ => Some(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::create_database;
    use crate::import::{collect_entries, ImportRun, Unreadable};
    use crate::job::{JobControl, ERR_CANCELLED};
    use std::io::Write;
    use std::time::{Duration, Instant};

    fn plugin(source: &str) -> RhaiImportPlugin {
        RhaiImportPlugin {
            info: PluginInfo::default(),
            script: create_sandboxed_engine(|| None).compile(source).unwrap(),
        }
    }

    fn run(source: &str, input: &str) -> Result<Vec<DiaryEntry>, String> {
        collect_entries(&plugin(source), ImportReader::from_bytes(input))
    }

    fn titles(source: &str, input: &str) -> Vec<String> {
        let entries = run(source, input).unwrap();
        entries.into_iter().map(|entry| entry.title).collect()
    }

    const BY_LINE: &str = r#"
fn parse() {
    let line = read_line();
    while line != () {
        if line != "" { add_entry(#{ date: "2024-01-01", title: line }); }
        line = read_line();
    }
}
"#;

    #[test]
    fn a_list_and_a_single_entry_give_the_same_result() {
        let fields = r##"#{ date: item.date, title: item.title, text: item.text, font_family: "Georgia", font_size: 14.0 }"##;
        let list = format!(
            "fn parse(content) {{ let all = []; for item in parse_json(content) {{ all += {fields}; }} all }}"
        );
        let single = format!(
            "fn parse() {{ for item in parse_json(read(8_000_000)) {{ add_entry({fields}); }} }}"
        );
        let input = r#"[{"date":"2024-03-01","title":"A","text":"<p>One two</p>"},
            {"date":"2024-03-02","title":"","text":""},
            {"date":"2024-03-02","title":"B","text":"<b>x</b><script>y</script>"}]"#;
        let [old, new] = [list, single].map(|source| {
            let mut entries = run(&source, input).unwrap();
            for entry in &mut entries {
                entry.date_created.clear();
                entry.date_updated.clear();
            }
            entries
        });
        assert_eq!(
            serde_json::to_value(&old).unwrap(),
            serde_json::to_value(&new).unwrap()
        );
        assert_eq!(old.len(), 2);
        assert_eq!(old[0].word_count, 2);
        let metadata = old[0].metadata.as_ref().unwrap();
        assert_eq!(metadata.font_family.as_deref(), Some("Georgia"));
        assert_eq!(metadata.font_size, Some(14.0));
    }

    #[test]
    fn an_entry_without_font_fields_has_no_metadata() {
        assert!(run(BY_LINE, "a").unwrap()[0].metadata.is_none());
    }

    #[test]
    fn a_script_reads_lines_and_parts() {
        assert_eq!(titles(BY_LINE, "a\r\n\nb"), ["a", "b"]);
        let by_part = r#"
fn parse() {
    let part = read(2);
    while part != () { add_entry(#{ date: "2024-01-01", title: part }); part = read(2); }
}"#;
        assert_eq!(titles(by_part, "é€😀bc"), ["é€", "😀b", "c"]);
    }

    #[test]
    fn a_closure_can_change_an_entry_before_it_is_added() {
        let source = r#"
fn parse() {
    let entry = #{ date: "2024-01-01", title: "a" };
    let change = || { entry.title += "b"; };
    change.call();
    add_entry(entry);
}"#;
        assert_eq!(titles(source, ""), ["ab"]);
    }

    #[test]
    fn the_form_without_a_parameter_runs_when_both_exist() {
        let source = format!(
            r##"{BY_LINE} fn parse(content) {{ [#{{ date: "2024-01-01", title: "old" }}] }}"##
        );
        assert_eq!(titles(&source, "new"), ["new"]);
    }

    #[test]
    fn a_function_of_the_script_wins_over_a_function_of_fenmark() {
        let source = r#"
fn read_line() { "mine" }
fn parse(content) { [#{ date: "2024-01-01", title: read_line() }] }"#;
        assert_eq!(titles(source, ""), ["mine"]);
    }

    #[test]
    fn a_returned_list_is_refused_in_the_form_without_a_parameter() {
        for body in [
            r#"add_entry(#{ date: "2024-01-01", title: "a" }); [#{ date: "2024-01-01", title: "b" }]"#,
            r#"[#{ date: "2024-01-01", title: "b" }]"#,
        ] {
            let error = run(&format!("fn parse() {{ {body} }}"), "").unwrap_err();
            assert!(error.contains("must not return a list"), "{error}");
        }
    }

    #[test]
    fn the_original_error_ends_the_script_also_inside_try() {
        // In functions, because a debug build of Rhai refuses deep expressions.
        let functions = r#"
fn bad() { add_entry(#{ date: "2024-02-30", title: "a" }); }
fn in_map() { [1].map(|x| bad()); }
fn in_sort() { let a = [2, 1]; a.sort(|x, y| { bad(); 0 }); }
"#;
        for (call, expected) in [
            ("bad()", "invalid date"),
            ("in_map()", "invalid date"),
            // `sort` ignores the error of its callback.
            ("in_sort()", "invalid date"),
            (
                r#"add_entry(#{ title: "a" })"#,
                "has no 'date' string field",
            ),
            ("add_entry(1)", "is not a map"),
            ("read(0)", "read(0)"),
            ("read(-1)", "read(-1)"),
            ("read(8_000_001)", "read(8000001)"),
            ("read(5)", "not a UTF-8 text"),
            ("read_line()", "not a UTF-8 text"),
        ] {
            let source = format!(
                r#"{functions}
fn parse() {{
    try {{ {call}; }} catch {{ }}
    add_entry(#{{ date: "2024-01-01", title: "after" }});
}}"#
            );
            let input = ImportReader::from_bytes(*b"\xff\xfe");
            let error = collect_entries(&plugin(&source), input).unwrap_err();
            assert!(error.contains(expected), "{call}: {error}");
            assert!(!error.contains("Rhai"), "{call}: {error}");
        }
    }

    #[test]
    fn an_error_of_the_script_itself_can_be_caught() {
        let source = r#"
fn parse() {
    try { parse_json("{"); } catch { add_entry(#{ date: "2024-01-01", title: "caught" }); }
}"#;
        assert_eq!(titles(source, ""), ["caught"]);
        let error = run(r#"fn parse() { throw "my text" }"#, "").unwrap_err();
        assert!(error.starts_with("Rhai script error: "), "{error}");
        assert!(error.contains("my text"), "{error}");
    }

    #[test]
    fn a_returned_entry_that_is_not_valid_names_its_index() {
        let error = run(r#"fn parse(c) { [#{ date: "2024-01-01" }, 5] }"#, "").unwrap_err();
        assert_eq!(error, "Entry at index 1 is not a map");
        let error = run(r#"fn parse(c) { [#{ title: "a" }] }"#, "").unwrap_err();
        assert_eq!(error, "Entry at index 0 has no 'date' string field");
        let error = run("fn parse(c) { 1 }", "").unwrap_err();
        assert!(error.contains("must return a list"), "{error}");
    }

    #[test]
    fn a_script_gives_tags() {
        // `()` is the `null` of `parse_json`.
        let entries = r##"[
            #{ date: "2024-01-01", title: "A", tags: ["travel", "work"] },
            #{ date: "2024-01-01", title: "B", tags: () },
            #{ date: "2024-01-01", title: "C" }]"##;
        for source in [
            format!("fn parse() {{ for entry in {entries} {{ add_entry(entry); }} }}"),
            format!("fn parse(content) {{ {entries} }}"),
        ] {
            let db = create_database(":memory:", "test".to_string()).unwrap();
            let file = tempfile::NamedTempFile::new().unwrap();
            let run = ImportRun::start(Arc::new(plugin(&source)), file.path(), Arc::default());
            let result = run.unwrap().store(&db, Unreadable::Refuse).unwrap();
            assert_eq!(result.entries_imported, 3);
            let tags: Vec<_> = crate::db::get_tags_names_map(&db)
                .unwrap()
                .into_values()
                .collect();
            assert_eq!(tags, [["travel", "work"]], "{source}");
        }
    }

    #[test]
    fn tags_that_are_not_a_list_of_strings_stop_the_import() {
        for tags in [r#""work""#, "[1]", r#"["work", ()]"#] {
            let source =
                format!(r#"fn parse() {{ add_entry(#{{ date: "2024-01-01", tags: {tags} }}); }}"#);
            assert_eq!(
                run(&source, "").unwrap_err(),
                "An entry of the script has a 'tags' field that is not a list of strings. Nothing \
                 was imported."
            );
        }
    }

    #[test]
    fn a_long_script_is_not_stopped() {
        // More than a million steps.
        for source in [
            r#"fn parse() { let n = 0; while n < 700_000 { n += 1; } add_entry(#{ date: "2024-01-01", title: `${n}` }); }"#,
            r#"fn parse(c) { let n = 0; while n < 700_000 { n += 1; } [#{ date: "2024-01-01", title: `${n}` }] }"#,
        ] {
            assert_eq!(titles(source, ""), ["700000"]);
        }
    }

    /// Stops an import while its script runs, and checks that its thread ends in time.
    fn stops(source: &str, cancel: bool) {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"text").unwrap();
        let job = Arc::new(JobControl::default());
        let run =
            ImportRun::start(Arc::new(plugin(source)), file.path(), Arc::clone(&job)).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        if cancel {
            job.cancel();
        }
        // Waits for the thread, but gives up after 2 seconds.
        drop(run);
        assert!(start.elapsed() < Duration::from_millis(1_500), "{source}");
    }

    #[test]
    fn an_endless_script_stops_after_a_cancel_and_after_the_end_of_the_store() {
        for body in [
            "let n = 0; loop { n += 1; }",
            "let n = 0; loop { try { n += 1; } catch { n = 0; } }",
            "loop { [3, 2, 1].map(|x| x * 2); }",
            "loop { let a = [3, 2, 1]; a.sort(|x, y| x - y); }",
            "fn f() { let n = 0; loop { n += 1; } } while true { try { f(); } catch { } }",
        ] {
            let (functions, body) = match body.strip_prefix("fn f()") {
                Some(_) => body.split_at(body.find("while true").unwrap()),
                None => ("", body),
            };
            for head in ["parse()", "parse(content)"] {
                let source = format!("{functions} fn {head} {{ {body} }}");
                stops(&source, true);
                // Without a cancel, as after a failed write to the journal.
                stops(&source, false);
            }
        }
    }

    #[test]
    fn a_cancel_of_an_endless_script_is_the_result_of_the_import() {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let job = Arc::new(JobControl::default());
        let source = r#"fn parse() { loop { try { add_entry(#{ date: "2024-01-01", title: "a" }); } catch { } } }"#;
        let run =
            ImportRun::start(Arc::new(plugin(source)), file.path(), Arc::clone(&job)).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                job.cancel();
            });
            let error = run.store(&db, Unreadable::Refuse).unwrap_err();
            assert_eq!(error, ERR_CANCELLED);
        });
        assert!(crate::db::get_all_entries(&db).unwrap().is_empty());
    }

    #[test]
    fn an_import_of_5000_entries_as_a_list_fits_the_limits() {
        let source = r#"
fn parse(content) {
    let entries = [];
    for item in parse_json(content).entries {
        entries += #{ date: item.date, title: item.title, text: item.text };
    }
    entries
}
"#;
        let items: Vec<_> = (0..5_000)
            .map(|i| {
                serde_json::json!({
                    "id": i, "date": "2024-01-01", "title": format!("Entry {i}"),
                    "text": "<p>Some text of a normal day.</p>", "word_count": 6,
                    "date_created": "2024-01-01T00:00:00Z", "date_updated": "2024-01-01T00:00:00Z",
                })
            })
            .collect();
        let titles = titles(source, &serde_json::json!({ "entries": items }).to_string());
        assert_eq!(titles.len(), 5_000);
        assert_eq!(titles[4_999], "Entry 4999");
    }
}
