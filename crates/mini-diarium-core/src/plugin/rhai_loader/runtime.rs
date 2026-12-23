//! Sandboxed Rhai engine and the wrapper of an export script. [`super::import_script`] has the
//! import scripts.

use crate::db::queries::DiaryEntry;
use crate::plugin::{ExportOutput, ExportPlugin, PluginInfo};
use rhai::{Array, Dynamic, Engine, EvalAltResult, ImmutableString, Map, Position, Scope, AST};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Steps of one run of an export script.
const MAX_OPERATIONS: u64 = 1_000_000;

/// Largest number of array items, and of map fields, in one value. Rhai adds up nested
/// values, so a list of 5,000 entries with 8 fields counts as 40,000 fields.
const MAX_COLLECTION_SIZE: usize = 1_000_000;

/// Largest number of bytes of text in one value, nested values added up.
const MAX_STRING_SIZE: usize = 100 * 1024 * 1024;

/// Create a sandboxed Rhai engine with host-provided helper functions.
///
/// The `import` statement does not exist here: the `no_module` feature of the crate
/// (see `Cargo.toml`) removes it, together with the module resolver that reads files.
///
/// Rhai calls `stop` before each step, also inside callbacks. A value ends the script, and `try`
/// cannot catch that. There is no other limit for an endless loop.
pub(super) fn create_sandboxed_engine(
    stop: impl Fn() -> Option<Dynamic> + Send + Sync + 'static,
) -> Engine {
    let mut engine = Engine::new();

    // Safety limits
    engine.set_max_call_levels(32);
    engine.set_max_string_size(MAX_STRING_SIZE);
    engine.set_max_array_size(MAX_COLLECTION_SIZE);
    engine.set_max_map_size(MAX_COLLECTION_SIZE);

    engine.on_progress(move |_| stop());

    // `eval` runs text as code, which hides behavior from a person who reads the script.
    // Disabled as a symbol, so the script does not compile.
    engine.disable_symbol("eval");

    // `sleep` blocks the thread and counts as one operation, so the operation limit does not
    // stop it. These overloads replace the ones of the standard package.
    engine.register_fn("sleep", |_: i64| sleep_refused());
    engine.register_fn("sleep", |_: f64| sleep_refused());

    // By default both write to the standard output, where journal text could end up in a
    // terminal or a system log.
    engine.on_print(|_| {});
    engine.on_debug(|_, _, _| {});

    // Rhai checks the size of a value after a function returns it. One `replace` call can ask
    // for terabytes, and a failed allocation ends the process, so these overloads check first.
    engine.register_fn("replace", |s: &mut ImmutableString, a: &str, b: &str| {
        replace_text(s, a, b)
    });
    engine.register_fn("replace", |s: &mut ImmutableString, a: &str, b: char| {
        replace_text(s, a, b.encode_utf8(&mut [0; 4]))
    });
    engine.register_fn("replace", |s: &mut ImmutableString, a: char, b: &str| {
        replace_text(s, a.encode_utf8(&mut [0; 4]), b)
    });
    engine.register_fn("replace", |s: &mut ImmutableString, a: char, b: char| {
        replace_text(s, a.encode_utf8(&mut [0; 4]), b.encode_utf8(&mut [0; 4]))
    });

    // Host functions
    engine.register_fn(
        "parse_json",
        |s: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            check_json_size(s)?;
            serde_json::from_str::<Dynamic>(s)
                .map_err(|e| format!("parse_json failed: {}", e).into())
        },
    );

    engine.register_fn("count_words", |s: &str| -> i64 {
        crate::db::queries::count_words(s) as i64
    });

    engine.register_fn("now_rfc3339", || -> String {
        chrono::Utc::now().to_rfc3339()
    });

    engine.register_fn("html_to_markdown", |s: &str| -> String {
        crate::export::markdown::html_to_markdown(s)
    });

    engine
}

/// Stops one run after [`MAX_OPERATIONS`] steps, so use it for one engine and one run.
///
/// Rhai gives each callback of `map`, `filter`, `sort` and similar functions its own copy of its
/// operation counter, so `Engine::set_max_operations` does not limit them together.
fn operation_limit() -> impl Fn() -> Option<Dynamic> + Send + Sync + 'static {
    let operations = AtomicU64::new(0);
    move || {
        (operations.fetch_add(1, Ordering::Relaxed) >= MAX_OPERATIONS)
            .then(|| "too many operations".into())
    }
}

fn sleep_refused() -> Result<(), Box<EvalAltResult>> {
    Err("sleep is not available in plugins".into())
}

/// The error that Rhai itself returns for a value above a limit.
fn too_large(what: &str) -> Box<EvalAltResult> {
    EvalAltResult::ErrorDataTooLarge(what.into(), Position::NONE).into()
}

fn replace_text(
    string: &mut ImmutableString,
    find: &str,
    with: &str,
) -> Result<(), Box<EvalAltResult>> {
    if string.is_empty() {
        return Ok(());
    }
    let matches = string.matches(find).count();
    let kept = string.len() - matches * find.len();
    if kept.saturating_add(matches.saturating_mul(with.len())) > MAX_STRING_SIZE {
        return Err(too_large("Length of string"));
    }
    if matches > 0 {
        *string = string.replace(find, with).into();
    }
    Ok(())
}

/// Refuses JSON that is certain to exceed `MAX_COLLECTION_SIZE`, before the parser builds it:
/// the values need many times the memory of the text.
///
/// The count of fields is exact. The count of items is a bound that no permitted value
/// exceeds: each comma separates two fields or items, and each container is itself a field
/// or an item, except the outer one. Rhai checks the exact count of the parsed value.
fn check_json_size(json: &str) -> Result<(), Box<EvalAltResult>> {
    let (mut fields, mut commas, mut containers) = (0usize, 0usize, 0usize);
    let (mut in_string, mut escaped) = (false, false);
    for byte in json.bytes() {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => (),
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b':' => fields += 1,
            b',' => commas += 1,
            b'[' | b'{' => containers += 1,
            _ => (),
        }
    }
    if fields > MAX_COLLECTION_SIZE {
        return Err(too_large("Size of object map"));
    }
    let most = fields + MAX_COLLECTION_SIZE;
    if commas > most || containers > most + 1 {
        return Err(too_large("Size of array"));
    }
    Ok(())
}

/// Convert `Vec<DiaryEntry>` into a Rhai-compatible array of maps.
fn entries_to_rhai_array(entries: Vec<DiaryEntry>) -> Array {
    entries
        .into_iter()
        .map(|e| {
            let mut map = Map::new();
            map.insert("date".into(), Dynamic::from(e.date));
            map.insert("title".into(), Dynamic::from(e.title));
            map.insert("text".into(), Dynamic::from(e.text));
            map.insert("word_count".into(), Dynamic::from(e.word_count as i64));
            map.insert("date_created".into(), Dynamic::from(e.date_created));
            map.insert("date_updated".into(), Dynamic::from(e.date_updated));
            if let Some(ref meta) = e.metadata {
                if let Some(ref ff) = meta.font_family {
                    map.insert("font_family".into(), Dynamic::from(ff.clone()));
                }
                if let Some(fs) = meta.font_size {
                    map.insert("font_size".into(), Dynamic::from(fs));
                }
            }
            Dynamic::from(map)
        })
        .collect()
}

// --- Wrapper structs ---
//
// Two threads can run the same script at the same time. The AST does not change after
// compilation, each run has its own engine, and the `sync` feature of the crate
// (see `Cargo.toml`) makes the reference counters inside the AST atomic.

pub(super) struct RhaiExportPlugin {
    pub(super) info: PluginInfo,
    pub(super) script: AST,
}

impl ExportPlugin for RhaiExportPlugin {
    fn info(&self) -> PluginInfo {
        self.info.clone()
    }

    fn export(
        &self,
        entries: Vec<DiaryEntry>,
        _tags: &HashMap<i64, Vec<String>>,
        // User scripts do not receive attachments yet; they see raw ref spans in `text`.
        _attachments: &crate::export::AttachmentsMap,
    ) -> Result<ExportOutput, String> {
        let engine = create_sandboxed_engine(operation_limit());
        let mut scope = Scope::new();
        let arr = entries_to_rhai_array(entries);
        // "export" is a reserved keyword in Rhai, so scripts use "format_entries" instead
        let content: String = engine
            .call_fn(&mut scope, &self.script, "format_entries", (arr,))
            .map_err(|e| format!("Rhai script error: {}", e))?;
        Ok(ExportOutput {
            content,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rhai_export_plugin_basic() {
        let source = r#"
// @name: Test Export
// @type: export
// @extensions: txt

fn format_entries(entries) {
    let out = "";
    for e in entries {
        out += e.date + ": " + e.title + "\n";
    }
    out
}
"#;
        let engine = create_sandboxed_engine(operation_limit());
        let ast = engine.compile(source).unwrap();
        let plugin = RhaiExportPlugin {
            info: PluginInfo {
                id: "test:rhai-export".into(),
                name: "Test Export".into(),
                file_extensions: vec!["txt".into()],
                builtin: false,
                ..Default::default()
            },
            script: ast,
        };

        let entries = vec![DiaryEntry {
            id: 1,
            date: "2024-06-15".into(),
            title: "My Day".into(),
            text: "<p>content</p>".into(),
            word_count: 1,
            date_created: "2024-06-15T00:00:00Z".into(),
            date_updated: "2024-06-15T00:00:00Z".into(),
            metadata: None,
            locked: false,
        }];

        let result = plugin
            .export(entries, &HashMap::new(), &HashMap::new())
            .unwrap();
        assert_eq!(result.content, "2024-06-15: My Day\n");
    }

    #[test]
    fn test_rhai_export_plugin_html_to_markdown_with_link() {
        // Any Rhai export plugin that calls the `html_to_markdown` host function
        // automatically gets the named-link → `[label](url)` conversion for free
        // once the Rust converter understands `<a>` tags. This test locks in
        // that contract so the host function never regresses.
        let source = r#"
// @name: Link Test Export
// @type: export
// @extensions: md

fn format_entries(entries) {
    let out = "";
    for e in entries {
        out += html_to_markdown(e.text) + "\n";
    }
    out
}
"#;
        let engine = create_sandboxed_engine(operation_limit());
        let ast = engine.compile(source).unwrap();
        let plugin = RhaiExportPlugin {
            info: PluginInfo {
                id: "test:rhai-link".into(),
                name: "Link Test Export".into(),
                file_extensions: vec!["md".into()],
                builtin: false,
                ..Default::default()
            },
            script: ast,
        };

        let entries = vec![DiaryEntry {
            id: 1,
            date: "2024-06-15".into(),
            title: "Title".into(),
            text: r#"<p>See <a href="https://example.com">Visit site</a> please</p>"#.into(),
            word_count: 4,
            date_created: "2024-06-15T00:00:00Z".into(),
            date_updated: "2024-06-15T00:00:00Z".into(),
            metadata: None,
            locked: false,
        }];

        let result = plugin
            .export(entries, &HashMap::new(), &HashMap::new())
            .unwrap();
        assert!(
            result.content.contains("[Visit site](https://example.com)"),
            "expected link in Rhai plugin output: {}",
            result.content
        );
    }

    #[test]
    fn test_entries_to_rhai_array_includes_metadata_fields() {
        let entries = vec![DiaryEntry {
            id: 1,
            date: "2024-01-01".into(),
            title: "Styled".into(),
            text: "<p>Content</p>".into(),
            word_count: 1,
            date_created: "2024-01-01T00:00:00Z".into(),
            date_updated: "2024-01-01T00:00:00Z".into(),
            metadata: Some(crate::db::queries::EntryMetadata {
                font_family: Some("Georgia".to_string()),
                font_size: Some(16.0),
            }),
            locked: false,
        }];
        let arr = entries_to_rhai_array(entries);
        let map = arr[0].clone().try_cast::<Map>().unwrap();
        assert_eq!(
            map.get("font_family")
                .and_then(|v| v.clone().into_string().ok())
                .as_deref(),
            Some("Georgia")
        );
        assert_eq!(
            map.get("font_size")
                .and_then(|v| v.clone().try_cast::<f64>()),
            Some(16.0)
        );
    }

    fn eval_error(script: &str) -> String {
        create_sandboxed_engine(operation_limit())
            .eval::<Dynamic>(script)
            .expect_err("the script must fail")
            .to_string()
    }

    #[test]
    fn test_eval_is_not_reachable_through_a_function_pointer() {
        for script in [
            r#"Fn("eval").call("40 + 2")"#,
            r#"let name = "ev" + "al"; Fn(name).call("40 + 2")"#,
            r#"let name = "ev" + "al"; call(Fn(name), "40 + 2")"#,
        ] {
            eval_error(script);
        }
    }

    #[test]
    fn test_sleep_returns_an_error_at_once() {
        let start = std::time::Instant::now();
        for script in [
            "sleep(30)",
            "sleep(30.0)",
            "30.sleep()",
            r#"Fn("sleep").call(30)"#,
        ] {
            let error = eval_error(script);
            assert!(
                error.contains("sleep is not available"),
                "{script}: {error}"
            );
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn test_print_and_debug_write_nothing_to_the_standard_output() {
        const PROBE: &str = "MINI_DIARIUM_TEST_PRINT_PROBE";
        // The test runs itself in a child process, because the output of the sandbox can only
        // be observed from outside the process that runs it.
        if std::env::var_os(PROBE).is_some() {
            println!("probe-control");
            create_sandboxed_engine(operation_limit())
                .run(r#"print("probe-print"); debug("probe-debug");"#)
                .unwrap();
            return;
        }
        let (_, module) = module_path!().split_once("::").unwrap();
        let name = format!("{module}::test_print_and_debug_write_nothing_to_the_standard_output");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env(PROBE, "1")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{text}");
        assert!(text.contains("probe-control"), "{text}");
        assert!(!text.contains("probe-print"), "{text}");
        assert!(!text.contains("probe-debug"), "{text}");
    }

    #[test]
    fn test_array_and_map_sizes_are_limited() {
        let error = eval_error("let a = []; a.pad(1_000_001, 0); a");
        assert!(error.contains("Size of array"), "{error}");

        let engine = create_sandboxed_engine(operation_limit());
        let parse = |json: String| {
            let mut scope = Scope::new();
            scope.push("json", json);
            engine.eval_with_scope::<Dynamic>(&mut scope, "parse_json(json)")
        };
        let array = |len: usize| format!("[{}0]", "0,".repeat(len - 1));
        assert!(parse(array(MAX_COLLECTION_SIZE)).is_ok());
        let error = parse(array(MAX_COLLECTION_SIZE + 1))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Size of array"), "{error}");

        // 200,001 maps with 5 fields each.
        let maps = vec![r#"{"a":0,"b":0,"c":0,"d":0,"e":0}"#; 200_001].join(",");
        let error = parse(format!("[{maps}]")).unwrap_err().to_string();
        assert!(error.contains("Size of object map"), "{error}");
    }

    #[test]
    fn test_json_size_check_counts_structure_only() {
        let big = MAX_COLLECTION_SIZE + 1;
        assert!(check_json_size(&format!("[{}]", "[],".repeat(2 * big))).is_err());
        assert!(check_json_size(&"[".repeat(2 * big)).is_err());
        assert!(check_json_size(&format!("{{{}}}", r#""a":0,"#.repeat(big))).is_err());
        // Text can hold any number of these characters, escaped quotes included.
        let text = r#"\",:[{\\"#.repeat(2 * big);
        assert!(check_json_size(&format!(r#"["{text}"]"#)).is_ok());
    }

    #[test]
    fn test_callbacks_share_the_operation_limit() {
        // Each callback stays below the limit, all of them together do not.
        // The loops change a variable, because the optimizer removes a loop without effect.
        for script in [
            "[1, 2, 3, 4, 5].map(|x| { let n = 0; while n < 60_000 { n += 1; } x })",
            "[1, 2, 3, 4, 5].filter(|x| { let n = 0; while n < 60_000 { n += 1; } true })",
            "let a = [5, 4, 3, 2, 1]; a.sort(|x, y| { let n = 0; while n < 60_000 { n += 1; } x - y }); a",
        ] {
            eval_error(script);
        }
    }

    #[test]
    fn test_replace_checks_the_size_before_it_builds_the_text() {
        // The result would have 4 TB, so a check after the call comes too late.
        let build = "let s = \"a\"; for i in 0..21 { s += s; }";
        for call in [
            r#"s.replace("a", s)"#,
            "s.replace('a', s)",
            r#"s.replace("", s)"#,
        ] {
            let error = eval_error(&format!("{build} {call}; s"));
            assert!(error.contains("Length of string"), "{call}: {error}");
        }
    }

    #[test]
    fn test_replace_works_as_in_the_standard_package() {
        for (call, expected) in [
            (r#"s.replace("ll", "L")"#, "heLo"),
            (r#"s.replace("l", "(l)")"#, "he(l)(l)o"),
            (r#"s.replace('l', "")"#, "heo"),
            (r#"s.replace("ll", 'x')"#, "hexo"),
            ("s.replace('l', 'x')", "hexxo"),
            (r#"s.replace("", "-")"#, "-h-e-l-l-o-"),
            (r#"s.replace("z", "y")"#, "hello"),
        ] {
            let script = format!(r#"let s = "hello"; {call}; s"#);
            let result = create_sandboxed_engine(operation_limit())
                .eval::<String>(&script)
                .unwrap();
            assert_eq!(result, expected, "{call}");
        }
    }
}
