//! Discovery, loading, installation and removal of user-authored `.rhai` plugins.
//!
//! Split by responsibility: [`metadata`] (script header parsing), [`validate`] (the checks of a
//! script), [`install`] (changes to the plugins folder), [`runtime`] (sandboxed engine),
//! [`import_script`] and [`export_script`]. The directory lifecycle and the loader stay here.

use super::builtins::register_all;
use super::registry::PluginRegistry;
use super::{PluginFailure, PluginKind};
use export_script::RhaiExportPlugin;
use import_script::RhaiImportPlugin;
use log::{info, warn};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

mod export_script;
mod import_script;
mod install;
mod metadata;
mod runtime;
mod validate;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod toolittle_tagebuch;

pub use install::{inspect_script, install_script, remove_script, ReplacedPlugin, ScriptPreview};
pub use validate::{validate_script, PluginError, ValidatedScript};

// Keep plugin docs in one place: the generated `{app_data_dir}/plugins/README.md`
// is a direct copy of this repository guide.
const PLUGINS_README: &str = include_str!("../../../../../docs/user-plugins/USER_PLUGIN_GUIDE.md");

/// The guide in the plugins folder.
pub const README_FILE: &str = "README.md";

/// Largest script file that is loaded. A script is hand-written text of some kilobytes.
const MAX_SCRIPT_BYTES: u64 = 1024 * 1024;

/// The file in the app data folder that says that [`migrate_journal_plugins`] has run. It is
/// not in the plugins folder, because a user can delete that folder.
const MIGRATION_MARKER: &str = "journal-plugins-copied";

/// Reads a script, and never more than one byte over the limit.
fn read_script(path: &Path) -> Result<String, PluginError> {
    let unreadable = |e: std::io::Error| PluginError::Unreadable(e.kind().to_string());
    // Only a normal file: opening a pipe would wait for a writer.
    if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err(PluginError::Unreadable("not a file".to_string()));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_SCRIPT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() as u64 > MAX_SCRIPT_BYTES {
        return Err(PluginError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| PluginError::Unreadable("not UTF-8 text".to_string()))
}

/// macOS keeps file attributes in a second file `._name` on drives without support for them, for
/// example exFAT. Such a file has the extension of the script, but is not a script.
fn is_script(path: &Path) -> bool {
    let sidecar = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("._"));
    !sidecar
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rhai"))
}

/// Makes the plugins folder, and writes [`PLUGINS_README`] when the file is missing or old.
///
/// The README is a generated file, so a change that a user made to it is lost.
pub fn ensure_plugins_dir(plugins_dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(plugins_dir) {
        warn!(
            "Failed to create plugins directory '{}': {}",
            plugins_dir.display(),
            e
        );
        return;
    }
    let readme = plugins_dir.join(README_FILE);
    if is_current_readme(&readme) {
        return;
    }
    if let Err(e) = install::write_atomic(plugins_dir, &readme, PLUGINS_README.as_bytes()) {
        warn!("Failed to write plugins README: {}", e.kind());
    }
}

/// Reads the file only when it is a normal file of the correct size.
fn is_current_readme(readme: &Path) -> bool {
    std::fs::symlink_metadata(readme)
        .is_ok_and(|meta| meta.is_file() && meta.len() == PLUGINS_README.len() as u64)
        && std::fs::read(readme).is_ok_and(|text| text == PLUGINS_README.as_bytes())
}

/// One-time migration: copies `.rhai` files from the `plugins` folder of each journal folder to
/// the central plugins folder. The originals stay in place.
///
/// Runs once for each app data folder. A shared or synced journal folder can therefore not add
/// a plugin later, and a plugin that the user removed does not come back. The marker is written
/// first: when that fails nothing is copied, because the next start would copy again.
pub fn migrate_journal_plugins(app_data_dir: &Path, journal_dirs: &[PathBuf]) {
    let marker = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(app_data_dir.join(MIGRATION_MARKER));
    match marker {
        Ok(_) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return,
        Err(e) => {
            warn!("Plugins of journal folders not copied: {}", e.kind());
            return;
        }
    }
    let plugins_dir = app_data_dir.join("plugins");
    if let Err(e) = std::fs::create_dir_all(&plugins_dir) {
        warn!("Failed to create central plugins directory: {}", e.kind());
        return;
    }
    for journal_dir in journal_dirs {
        copy_missing_scripts(&journal_dir.join("plugins"), &plugins_dir);
    }
}

fn copy_missing_scripts(from: &Path, to: &Path) {
    for path in script_files(from) {
        let Some(dest) = path.file_name().map(|name| to.join(name)) else {
            continue;
        };
        if dest.exists() {
            continue;
        }
        match std::fs::copy(&path, &dest) {
            Ok(_) => info!("Copied a plugin from a journal folder"),
            Err(e) => warn!("Failed to copy a plugin of a journal folder: {}", e.kind()),
        }
    }
}

/// The `.rhai` files directly inside `dir`, sorted. Empty when `dir` cannot be read.
fn script_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_script(path))
        .collect();
    files.sort();
    files
}

/// One script file in the plugins folder.
struct ScannedScript {
    path: PathBuf,
    file_name: String,
    /// The ID and type that the file claims, also when `result` is an error.
    id: String,
    kind: Option<PluginKind>,
    result: Result<ValidatedScript, PluginError>,
}

fn scan_script(path: PathBuf, app_version: &str) -> ScannedScript {
    let text = |part: Option<&std::ffi::OsStr>| {
        part.map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let stem = text(path.file_stem());
    let source = read_script(&path);
    let (id, kind) = validate::claimed_identity(source.as_deref().unwrap_or_default(), &stem);
    ScannedScript {
        file_name: text(path.file_name()),
        id,
        kind,
        result: source.and_then(|source| validate_script(&source, &stem, app_version)),
        path,
    }
}

/// Reads and checks every script in the plugins folder, in load order: of two files with the
/// same ID, the one that is named after the ID comes first.
fn scan_plugins(plugins_dir: &Path, app_version: &str) -> Vec<ScannedScript> {
    let mut scripts: Vec<ScannedScript> = script_files(plugins_dir)
        .into_iter()
        .map(|path| scan_script(path, app_version))
        .collect();
    // Stable: files of the same group stay sorted by name.
    scripts.sort_by_key(|script| {
        let name = script.id.strip_prefix(validate::ID_PREFIX);
        let expected = format!("{}.rhai", name.unwrap_or_default());
        // An exact match first, then a match that differs only in case, then the others.
        (
            expected.to_lowercase() != script.file_name.to_lowercase(),
            expected != script.file_name,
        )
    });
    scripts
}

/// Builds a registry with the built-in plugins and all valid scripts of the plugins folder.
/// The scripts that are not loaded are in [`PluginRegistry::failures`].
///
/// Reads and compiles files, so call it without a lock on the registry in use.
pub fn build_registry(plugins_dir: &Path, app_version: &str) -> PluginRegistry {
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    load_plugins(plugins_dir, app_version, &mut registry);
    registry
}

fn load_plugins(plugins_dir: &Path, app_version: &str, registry: &mut PluginRegistry) {
    ensure_plugins_dir(plugins_dir);
    let mut loaded: HashMap<String, String> = HashMap::new();
    for script in scan_plugins(plugins_dir, app_version) {
        let result = match (script.result, loaded.get(&script.id)) {
            (Ok(_), Some(file)) => Err(PluginError::DuplicateId(file.clone())),
            (result, _) => result,
        };
        match result {
            Ok(valid) => {
                info!("Loaded plugin '{}'", script.id);
                loaded.insert(script.id, script.file_name);
                register(valid, registry);
            }
            Err(reason) => {
                warn!("Plugin '{}' not loaded: {}", script.id, reason.code());
                registry.add_failure(PluginFailure {
                    id: script.id,
                    file_name: script.file_name,
                    reason,
                });
            }
        }
    }
}

fn register(valid: ValidatedScript, registry: &mut PluginRegistry) {
    let (info, script) = (valid.plugin.info, valid.ast);
    match valid.plugin.kind {
        PluginKind::Import => {
            registry.register_importer(Box::new(RhaiImportPlugin { info, script }));
        }
        PluginKind::Export => {
            registry.register_exporter(Box::new(RhaiExportPlugin { info, script }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{sample_entries, PLAIN_TEXT_TIMELINE_FIXTURE};
    use super::*;
    use crate::db::queries::with_write_transaction;
    use crate::db::{create_database, insert_entry, DatabaseConnection, DiaryEntry};
    use crate::export::test_support::export_text;
    use crate::import::{collect_entries, ImportReader};

    const APP: &str = "0.11.0";

    #[test]
    fn test_load_plugins_from_dir() {
        let dir = tempfile::tempdir().unwrap();

        // Write a valid import plugin
        let script = "// @name: Temp Plugin\n// @type: import\n// @extensions: txt\nfn parse(content) { [] }";
        std::fs::write(dir.path().join("test_plugin.rhai"), script).unwrap();

        // Write a non-.rhai file (should be ignored)
        std::fs::write(dir.path().join("readme.txt"), "not a plugin").unwrap();

        let mut registry = PluginRegistry::new();
        load_plugins(dir.path(), APP, &mut registry);

        assert_eq!(registry.list_importers().len(), 1);
        assert_eq!(registry.list_importers()[0].id, "rhai:test_plugin");
        assert_eq!(registry.list_importers()[0].name, "Temp Plugin");

        // README.md should be created
        assert!(dir.path().join("README.md").exists());
    }

    #[test]
    fn test_old_readme_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let readme = dir.path().join(README_FILE);
        std::fs::write(&readme, "Restart Mini Diarium").unwrap();

        ensure_plugins_dir(dir.path());

        assert_eq!(std::fs::read_to_string(&readme).unwrap(), PLUGINS_README);
        // No temporary file stays.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn test_current_readme_is_not_written_again() {
        let dir = tempfile::tempdir().unwrap();
        ensure_plugins_dir(dir.path());
        let readme = dir.path().join(README_FILE);
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        let file = std::fs::File::options().write(true).open(&readme).unwrap();
        file.set_modified(old).unwrap();
        drop(file);

        ensure_plugins_dir(dir.path());

        let modified = std::fs::metadata(&readme).unwrap().modified().unwrap();
        assert_eq!(modified, old);
    }

    #[test]
    fn test_load_export_plugin_fixture_from_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("plain-text-timeline.rhai"),
            PLAIN_TEXT_TIMELINE_FIXTURE,
        )
        .unwrap();

        let mut registry = PluginRegistry::new();
        load_plugins(dir.path(), APP, &mut registry);

        let exporters = registry.list_exporters();
        assert_eq!(exporters.len(), 1);
        assert_eq!(exporters[0].id, "rhai:plain-text-timeline");
        assert_eq!(exporters[0].name, "Plain Text Timeline");
        assert_eq!(exporters[0].file_extensions, vec!["txt"]);
        assert!(!exporters[0].builtin);
    }

    #[test]
    fn test_rhai_export_plugin_fixture_output() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("plain-text-timeline.rhai"),
            PLAIN_TEXT_TIMELINE_FIXTURE,
        )
        .unwrap();

        let mut registry = PluginRegistry::new();
        load_plugins(dir.path(), APP, &mut registry);

        let plugin = registry.find_exporter("rhai:plain-text-timeline").unwrap();
        let output = export_text(plugin.as_ref(), journal_of(sample_entries())).unwrap();
        let expected = format!(
            "2024-01-01 | (untitled)\n{}\n---\n2024-01-02 | Second\n{}",
            crate::export::markdown::html_to_markdown("<p>First body</p>"),
            crate::export::markdown::html_to_markdown("<p>Second body</p>")
        );

        assert_eq!(output, expected);
    }

    fn journal_of(entries: Vec<DiaryEntry>) -> DatabaseConnection {
        let db = create_database(":memory:", "test".to_string()).unwrap();
        with_write_transaction(&db, || {
            entries
                .iter()
                .try_for_each(|entry| insert_entry(&db, entry).map(|_| ()))
        })
        .unwrap();
        db
    }

    /// The scripts of a Markdown page, in the order of the page.
    fn templates(page: &str) -> Vec<String> {
        page.replace("\r\n", "\n")
            .split("```rhai\n")
            .skip(1)
            .map(|rest| rest.split("```").next().unwrap().to_string())
            .collect()
    }

    fn import_with(script: &str, input: &str) -> Vec<(String, String, String)> {
        let registry = load_script(script);
        let importer = registry
            .find_importer("rhai:script")
            .expect("the script loads as an import plugin");
        collect_entries(importer.as_ref(), ImportReader::from_bytes(input))
            .unwrap()
            .into_iter()
            .map(|entry| (entry.date, entry.title, entry.text))
            .collect()
    }

    fn entry(date: &str, title: &str, text: &str) -> (String, String, String) {
        (date.into(), title.into(), text.into())
    }

    fn check_lines_template(script: &str) {
        let input = concat!(
            r#"{"date": "2024-01-05", "title": "Friday", "text": "<p>Hello</p>"}"#,
            "\n\n",
            r#"{"date": "2024-01-06", "title": "Saturday", "text": "<p>Bye</p>"}"#,
        );
        assert_eq!(
            import_with(script, input),
            [
                entry("2024-01-05", "Friday", "<p>Hello</p>"),
                entry("2024-01-06", "Saturday", "<p>Bye</p>"),
            ]
        );
    }

    fn check_export_template(script: &str) {
        let registry = load_script(script);
        let exporter = registry
            .find_exporter("rhai:script")
            .expect("the script loads as an export plugin");
        assert_eq!(
            export_text(exporter.as_ref(), journal_of(sample_entries())).unwrap(),
            "2024-01-01 - \nFirst body\n\n2024-01-02 - Second\nSecond body\n\n"
        );
    }

    #[test]
    fn every_template_of_the_plugin_guide_works() {
        let [export, lines, records, json]: [String; 4] = templates(PLUGINS_README)
            .try_into()
            .expect("a new template needs a check here");
        check_export_template(&export);
        check_lines_template(&lines);

        // The second record starts after the first 100,000 characters, and the parts cut a separator.
        for padding in 99_970..99_990 {
            let long = "a".repeat(padding);
            let input =
                format!("2024-01-05;Friday;{long}###\n2024-01-06;Saturday;1 < 2; 3 & 4###\n");
            assert_eq!(
                import_with(&records, &input),
                [
                    entry("2024-01-05", "Friday", &format!("<p>{long}</p>")),
                    entry("2024-01-06", "Saturday", "<p>1 &lt; 2; 3 &amp; 4</p>"),
                ]
            );
        }

        assert_eq!(
            import_with(
                &json,
                r#"[{"date": "2024-01-05", "title": "Friday", "text": "<p>Hello</p>"}]"#
            ),
            [entry("2024-01-05", "Friday", "<p>Hello</p>")]
        );
    }

    #[test]
    fn every_template_of_the_user_documentation_works() {
        for page in [
            include_str!("../../../../../docs/USER_GUIDE.md"),
            include_str!("../../../../../website/docs-src/06-plugins.md"),
        ] {
            let [import, export]: [String; 2] = templates(page)
                .try_into()
                .expect("a new template needs a check here");
            check_lines_template(&import);
            check_export_template(&export);
        }
    }

    fn load_script(source: &str) -> PluginRegistry {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("script.rhai"), source).unwrap();
        let mut registry = PluginRegistry::new();
        load_plugins(dir.path(), APP, &mut registry);
        registry
    }

    fn import_script(body: &str) -> String {
        format!("// @name: Test\n// @type: import\nfn parse(content) {{ {body} [] }}")
    }

    #[test]
    fn test_scripts_with_import_or_eval_are_refused_at_load() {
        assert_eq!(load_script(&import_script("")).list_importers().len(), 1);

        // A module that exists, so only the sandbox can be the reason for the refusal.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("module.rhai"), "fn f() { 1 }").unwrap();
        let module = dir.path().join("module").display().to_string();
        let module = module.replace('\\', "/");
        for body in [
            format!(r#"import "{module}" as m;"#),
            format!(r#"try {{ import "{module}" as m; }} catch {{ }}"#),
            r#"let path = "//server/share/" + content; import path as m;"#.to_string(),
            r#"eval("1");"#.to_string(),
            r#""1".eval();"#.to_string(),
            r#"let text = `${eval("1")}`;"#.to_string(),
        ] {
            let registry = load_script(&import_script(&body));
            assert!(registry.list_importers().is_empty(), "loaded: {body}");
        }
    }

    #[test]
    fn test_script_file_size_is_limited() {
        let script = import_script("");
        let padded = |len: usize| format!("{script}\n//{}", "x".repeat(len - script.len() - 3));
        let max = MAX_SCRIPT_BYTES as usize;
        assert_eq!(load_script(&padded(max)).list_importers().len(), 1);
        assert!(load_script(&padded(max + 1)).list_importers().is_empty());
    }

    #[test]
    fn test_export_of_5000_entries_fits_the_limits() {
        let registry = load_script(PLAIN_TEXT_TIMELINE_FIXTURE);
        let entry = sample_entries().remove(0);
        let entries = vec![entry; 5_000];
        let plugin = registry.find_exporter("rhai:script").unwrap();
        let output = export_text(plugin.as_ref(), journal_of(entries)).unwrap();
        assert_eq!(output.matches("First body").count(), 5_000);
    }

    #[test]
    fn test_scripts_that_do_not_load_are_reported_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, source: &str| {
            std::fs::write(dir.path().join(name), source).unwrap();
        };
        write("good.rhai", &import_script(""));
        write("no-header.rhai", "fn parse(content) { [] }");
        write("no-function.rhai", "// @name: A\n// @type: import");
        std::fs::write(dir.path().join("binary.rhai"), [0xff, 0xfe]).unwrap();

        let registry = build_registry(dir.path(), APP);
        assert!(registry.find_importer("rhai:good").is_some());
        let failures: Vec<_> = registry
            .failures()
            .iter()
            .map(|f| (f.id.as_str(), f.file_name.as_str(), f.reason.code()))
            .collect();
        assert_eq!(
            failures,
            [
                ("rhai:binary", "binary.rhai", "unreadable"),
                (
                    "rhai:no-function",
                    "no-function.rhai",
                    "missing_entry_point"
                ),
                ("rhai:no-header", "no-header.rhai", "missing_name"),
            ]
        );
    }

    #[test]
    fn test_of_two_scripts_with_the_same_id_the_file_named_after_it_loads() {
        let dir = tempfile::tempdir().unwrap();
        let script = |version: &str| {
            format!(
                "// @id: mine\n// @name: Test\n// @type: import\n// @version: {version}\n\
                 fn parse(content) {{ [] }}"
            )
        };
        std::fs::write(dir.path().join("a copy.rhai"), script("1")).unwrap();
        std::fs::write(dir.path().join("mine.rhai"), script("2")).unwrap();

        let registry = build_registry(dir.path(), APP);
        let plugin = registry.find("rhai:mine").unwrap();
        assert_eq!(plugin.info.version.as_deref(), Some("2"));
        assert_eq!(registry.failures().len(), 1);
        assert_eq!(registry.failures()[0].file_name, "a copy.rhai");
        assert_eq!(
            registry.failures()[0].reason,
            PluginError::DuplicateId("mine.rhai".into())
        );
    }

    #[test]
    fn test_built_in_plugins_are_in_the_built_registry() {
        let dir = tempfile::tempdir().unwrap();
        let registry = build_registry(dir.path(), APP);
        let all = registry.list_all();
        assert_eq!(all.len(), 7);
        assert!(all.iter().all(|plugin| plugin.info.builtin));
        assert!(registry.failures().is_empty());
    }

    #[test]
    fn test_two_threads_can_run_the_same_script() {
        use crate::import::{collect_entries, ImportReader};
        let registry = load_script(&import_script(
            r#"let parts = []; for i in 0..200 { parts += "text" + i; }"#,
        ));
        let plugin = registry.find_importer("rhai:script").unwrap();
        // The registry can go away while the plugin runs, as in a reload.
        drop(registry);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..20 {
                        let input = ImportReader::from_bytes("content");
                        collect_entries(plugin.as_ref(), input).unwrap();
                    }
                });
            }
        });
    }

    #[test]
    fn test_a_macos_sidecar_file_is_not_a_plugin() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("._bad.rhai"), [0, 5, 0x16, 7, 0xff]).unwrap();
        assert!(build_registry(dir.path(), APP).failures().is_empty());
    }

    #[test]
    fn test_journal_plugins_are_copied_only_once() {
        let app = tempfile::tempdir().unwrap();
        let journal = tempfile::tempdir().unwrap();
        let old = journal.path().join("plugins");
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("a.rhai"), "from the journal").unwrap();
        std::fs::write(old.join("kept.rhai"), "from the journal").unwrap();
        std::fs::write(old.join("notes.txt"), "no script").unwrap();
        std::fs::write(old.join("._a.rhai"), [0, 5, 0x16, 7]).unwrap();
        let plugins = app.path().join("plugins");
        std::fs::create_dir(&plugins).unwrap();
        std::fs::write(plugins.join("kept.rhai"), "installed").unwrap();
        let journals = [journal.path().to_path_buf(), app.path().join("missing")];

        migrate_journal_plugins(app.path(), &journals);
        assert_eq!(script_files(&plugins).len(), 2);
        let kept = std::fs::read_to_string(plugins.join("kept.rhai")).unwrap();
        assert_eq!(kept, "installed");
        assert!(old.join("a.rhai").exists());

        // A removed plugin does not come back, and the journal folder cannot add one.
        std::fs::remove_dir_all(&plugins).unwrap();
        std::fs::write(old.join("later.rhai"), "added by someone else").unwrap();
        migrate_journal_plugins(app.path(), &journals);
        assert!(script_files(&plugins).is_empty());
    }

    #[test]
    fn test_journal_plugins_are_not_copied_when_the_marker_cannot_be_written() {
        let app = tempfile::tempdir().unwrap();
        let journal = tempfile::tempdir().unwrap();
        std::fs::create_dir(journal.path().join("plugins")).unwrap();
        std::fs::write(journal.path().join("plugins").join("a.rhai"), "x").unwrap();
        let missing = app.path().join("missing");
        migrate_journal_plugins(&missing, &[journal.path().to_path_buf()]);
        assert!(!missing.exists());
    }

    #[test]
    fn test_a_plugins_folder_that_cannot_be_created_leaves_the_builtins() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("file");
        std::fs::write(&file, "not a folder").unwrap();

        let registry = build_registry(&file.join("plugins"), APP);

        assert!(registry.list_all().iter().all(|p| p.info.builtin));
        assert!(registry.find_importer("builtin:minidiary-json").is_some());
        assert!(registry.failures().is_empty());
    }

    /// An app folder and a journal folder that has the script `old.rhai`.
    fn migration_folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let (app, journal) = (root.path().join("app"), root.path().join("journal"));
        std::fs::create_dir_all(journal.join("plugins")).unwrap();
        std::fs::write(journal.join("plugins").join("old.rhai"), "// x").unwrap();
        (root, app, journal)
    }

    #[test]
    fn test_migration_copies_nothing_without_a_marker() {
        // The app folder does not exist, so the marker cannot be written.
        let (_root, app, journal) = migration_folders();
        migrate_journal_plugins(&app, &[journal]);
        assert!(!app.exists());
    }

    #[test]
    fn test_migration_survives_a_plugins_folder_that_cannot_be_created() {
        let (_root, app, journal) = migration_folders();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("plugins"), "a file").unwrap();
        migrate_journal_plugins(&app, &[journal]);
        assert_eq!(
            std::fs::read_to_string(app.join("plugins")).unwrap(),
            "a file"
        );
    }

    #[test]
    fn test_migration_continues_after_a_script_that_cannot_be_copied() {
        let (_root, app, journal) = migration_folders();
        std::fs::create_dir_all(&app).unwrap();
        // A folder with a script name cannot be copied as a file.
        std::fs::create_dir(journal.join("plugins").join("a.rhai")).unwrap();
        migrate_journal_plugins(&app, &[journal]);
        assert!(app.join("plugins").join("old.rhai").is_file());
    }
}
