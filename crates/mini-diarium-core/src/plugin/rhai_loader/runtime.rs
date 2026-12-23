//! The sandboxed Rhai engine of all scripts.

use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString, Position};

/// Largest number of array items, and of map fields, in one value. Rhai adds up nested
/// values, so a list of 5,000 entries with 8 fields counts as 40,000 fields.
const MAX_COLLECTION_SIZE: usize = 1_000_000;

/// Largest number of bytes of text in one value, nested values added up.
pub(super) const MAX_STRING_SIZE: usize = 100 * 1024 * 1024;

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

/// Ends the script after an error of Fenmark. `try` cannot catch `ErrorTerminated`, so a script
/// cannot skip a part that Fenmark refused. The caller keeps the error itself, because Rhai
/// reports only that the script ended.
pub(super) fn end_script<T>(result: Result<T, String>) -> Result<T, Box<EvalAltResult>> {
    result.map_err(|_| EvalAltResult::ErrorTerminated(Dynamic::UNIT, Position::NONE).into())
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

#[cfg(test)]
mod tests {
    use super::*;
    use rhai::Scope;

    fn eval_error(script: &str) -> String {
        create_sandboxed_engine(|| None)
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
            create_sandboxed_engine(|| None)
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

        let engine = create_sandboxed_engine(|| None);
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
            let result = create_sandboxed_engine(|| None)
                .eval::<String>(&script)
                .unwrap();
            assert_eq!(result, expected, "{call}");
        }
    }
}
