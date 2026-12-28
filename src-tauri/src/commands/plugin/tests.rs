use super::*;
use crate::db::DiaryEntry;
use crate::import::{EntrySink, ImportReader};
use crate::plugin::{register_all, ExportPlugin};
use mini_diarium_core::export::ExportHandle;

#[test]
fn test_list_import_plugins_returns_builtins() {
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let list = registry.list_importers();
    assert_eq!(list.len(), 4);
    assert!(list.iter().all(|p| p.builtin));
}

#[test]
fn test_list_export_plugins_returns_builtins() {
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let list = registry.list_exporters();
    assert_eq!(list.len(), 3);
    assert!(list.iter().all(|p| p.builtin));
}

/// A registry whose mutex a panic poisoned.
fn poisoned_registry() -> Mutex<PluginRegistry> {
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let registry = Mutex::new(registry);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = registry.lock().unwrap();
        panic!("deliberate panic while the registry was held");
    }));
    assert!(registry.is_poisoned());
    registry
}

#[test]
fn test_plugin_lists_recover_after_a_panic() {
    let registry = poisoned_registry();

    assert_eq!(list_import_plugins_inner(&registry).unwrap().len(), 4);
    assert_eq!(list_export_plugins_inner(&registry).unwrap().len(), 3);
    assert!(!registry.is_poisoned(), "the poison must be cleared");
}

impl SharedState for Arc<DiaryState> {
    fn diary(&self) -> &DiaryState {
        self
    }
}

fn session_of(state: &DiaryState) -> u64 {
    state.db.lock().unwrap().as_ref().unwrap().session_id()
}

/// Exports the open journal of `state` to `file`.
fn export_to(
    plugin_id: &str,
    file: &Path,
    state: &Arc<DiaryState>,
    registry: &Mutex<PluginRegistry>,
) -> Result<usize, String> {
    let filter = EntryFilter::default();
    let journal = SessionJournal {
        state: Arc::clone(state),
        session: session_of(state),
    };
    run_export_plugin_inner(plugin_id, file, &filter, journal, &Arc::default(), registry)
}

#[test]
fn test_export_with_a_filter_that_matches_nothing_keeps_the_old_file() {
    let (_fixture, state, db_path, _backups) =
        crate::commands::auth::test_helpers::make_state("plugin_export_no_match");
    *state.db.lock().unwrap() =
        Some(crate::db::create_database(&db_path, "test".to_string()).unwrap());
    let state = Arc::new(state);
    let out_dir = tempfile::tempdir().unwrap();
    let file = out_dir.path().join("export.json");
    std::fs::write(&file, "old").unwrap();
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let filter = EntryFilter {
        dates: Some(vec!["2024-01-10".into()]),
        ..EntryFilter::default()
    };
    let journal = SessionJournal {
        state: Arc::clone(&state),
        session: session_of(&state),
    };

    let result = run_export_plugin_inner(
        "builtin:json",
        &file,
        &filter,
        journal,
        &Arc::default(),
        &Mutex::new(registry),
    );

    assert_eq!(result, Err(crate::db::ERR_NO_ENTRIES_MATCH.to_string()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
}

#[test]
fn test_export_plugin_runs_after_a_panic() {
    let (_fixture, state, db_path, _backups) =
        crate::commands::auth::test_helpers::make_state("plugin_export_poisoned");
    *state.db.lock().unwrap() =
        Some(crate::db::create_database(&db_path, "test".to_string()).unwrap());
    let out_dir = tempfile::tempdir().unwrap();
    let file = out_dir.path().join("export.json");

    let result = export_to(
        "builtin:json",
        &file,
        &Arc::new(state),
        &poisoned_registry(),
    );

    assert_eq!(result, Ok(0));
}

/// A journal (password `test`) whose first entry has one attachment with `bytes`, so
/// two of them share all ids.
fn journal_with_attachment(bytes: &[u8]) -> tempfile::NamedTempFile {
    let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
    let db = crate::db::create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
    let entry_id = crate::db::insert_entry(
        &db,
        &DiaryEntry {
            id: 0,
            date: "2024-01-15".into(),
            title: "Entry".into(),
            text: "<p>body</p>".into(),
            word_count: 1,
            date_created: "2024-01-15T00:00:00Z".into(),
            date_updated: "2024-01-15T00:00:00Z".into(),
            metadata: None,
            locked: false,
        },
    )
    .unwrap();
    crate::db::add_attachment_to_entry(&db, entry_id, "notes.txt", bytes).unwrap();
    tmp
}

fn open(path: &std::path::Path, backups: &std::path::Path) -> crate::db::DatabaseConnection {
    crate::db::open_database(path, "test".to_string(), backups).unwrap()
}

/// Runs `then` before it reads the entries.
struct WaitingExporter(Box<dyn Fn() + Send + Sync>);

impl ExportPlugin for WaitingExporter {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "test:waiting".into(),
            ..Default::default()
        }
    }

    fn export(&self, handle: ExportHandle) -> Result<(), String> {
        handle.write("new")?;
        (self.0)();
        while handle.next_entry()?.is_some() {}
        Ok(())
    }
}

/// Exports journal A over a file with the text `old`, and runs `during` before the first
/// entry is read. Returns the result and the text of the file then.
fn export_with(
    during: impl Fn(&DiaryState, &Path, &Path, &Path) + Send + Sync + 'static,
) -> (Result<usize, String>, String) {
    let (_fixture, state, _db_path, backups) =
        crate::commands::auth::test_helpers::make_state("export_session");
    let state = Arc::new(state);
    let a = journal_with_attachment(b"journal A bytes");
    let b = journal_with_attachment(b"journal B bytes");
    *state.db.lock().unwrap() = Some(open(a.path(), &backups));
    let mut registry = PluginRegistry::new();
    let shared = Arc::clone(&state);
    let (path_a, path_b) = (a.path().to_owned(), b.path().to_owned());
    registry.register_exporter(Box::new(WaitingExporter(Box::new(move || {
        during(&shared, &path_a, &path_b, &backups)
    }))));
    let out_dir = tempfile::tempdir().unwrap();
    let file = out_dir.path().join("export.txt");
    std::fs::write(&file, "old").unwrap();
    let job = state.jobs.begin("1".into()).unwrap();
    let filter = EntryFilter::default();
    let journal = SessionJournal {
        state: Arc::clone(&state),
        session: session_of(&state),
    };
    let registry = Mutex::new(registry);
    let result = run_export_plugin_inner(
        "test:waiting",
        &file,
        &filter,
        journal,
        &job.control,
        &registry,
    );
    assert_eq!(
        std::fs::read_dir(out_dir.path()).unwrap().count(),
        1,
        "no temporary file may stay"
    );
    *state.db.lock().unwrap() = None;
    (result, std::fs::read_to_string(&file).unwrap())
}

#[test]
fn test_export_reads_the_session_of_its_start() {
    let (result, text) = export_with(|_, _, _, _| {});
    assert_eq!((result, text.as_str()), (Ok(1), "new"));
}

#[test]
fn test_export_refuses_another_session() {
    let switched = export_with(|state, _a, b, backups| {
        *state.db.lock().unwrap() = Some(open(b, backups));
    });
    let away_and_back = export_with(|state, a, b, backups| {
        *state.db.lock().unwrap() = Some(open(b, backups));
        *state.db.lock().unwrap() = Some(open(a, backups));
    });
    for (result, text) in [switched, away_and_back] {
        assert_eq!(result.unwrap_err(), ERR_EXPORT_JOURNAL_CHANGED);
        assert_eq!(text, "old");
    }
}

#[test]
fn test_a_lock_during_an_export_cancels_it() {
    let (result, text) = export_with(|state, _, _, _| {
        assert!(crate::commands::auth::lock_diary_inner(state).unwrap());
    });
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    assert_eq!(text, "old");
}

#[test]
fn test_export_refuses_journal_files() {
    let (_fixture, state, db_path, backups) =
        crate::commands::auth::test_helpers::make_state("export_protected");
    *state.db.lock().unwrap() =
        Some(crate::db::create_database(&db_path, "test".to_string()).unwrap());
    let state = Arc::new(state);
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let registry = Mutex::new(registry);
    let wal = PathBuf::from(format!("{}-wal", db_path.display()));
    for file in [&db_path, &wal, &backups.join("missing/export.json")] {
        let error = export_to("builtin:json", file, &state, &registry).unwrap_err();
        assert!(error.contains("used by the journal"), "{error}");
    }
    assert!(!backups.join("missing").exists());
}

#[test]
fn test_run_import_via_registry() {
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);

    let plugin = registry.find_importer("builtin:minidiary-json").unwrap();
    let json = r#"{"metadata":{"version":"3.3.0"},"entries":{"2024-01-01":{"title":"Test","text":"Hello","dateUpdated":"2024-01-01T00:00:00Z"}}}"#;
    let input = ImportReader::from_bytes(json.as_bytes().to_vec());
    let entries = crate::import::collect_entries(plugin.as_ref(), input).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "Test");
}

#[test]
fn test_run_export_plugin_inner_writes_markdown_and_attachment_asset() {
    let (_fixture, state, db_path, _backups) =
        crate::commands::auth::test_helpers::make_state("plugin_export_inner");
    let db = crate::db::create_database(&db_path, "test".to_string()).unwrap();
    let entry_id = crate::db::insert_entry(
        &db,
        &DiaryEntry {
            id: 0,
            date: "2024-01-15".into(),
            title: "With file".into(),
            text: "<p>body</p>".into(),
            word_count: 1,
            date_created: "2024-01-15T00:00:00Z".into(),
            date_updated: "2024-01-15T00:00:00Z".into(),
            metadata: None,
            locked: false,
        },
    )
    .unwrap();
    crate::db::add_attachment_to_entry(&db, entry_id, "notes.txt", b"attached bytes").unwrap();
    *state.db.lock().unwrap() = Some(db);
    let mut registry = PluginRegistry::new();
    register_all(&mut registry);
    let registry = Mutex::new(registry);

    let out_dir = tempfile::tempdir().unwrap();
    let md_path = out_dir.path().join("export.md");
    let result = export_to("builtin:markdown", &md_path, &Arc::new(state), &registry);

    assert_eq!(result, Ok(1));
    assert!(std::fs::read_to_string(&md_path)
        .unwrap()
        .contains("With file"));
    let asset = std::fs::read_dir(out_dir.path().join("assets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read(asset).unwrap(), b"attached bytes");
}

#[test]
fn test_unknown_plugin_is_refused() {
    let registry = Mutex::new(PluginRegistry::new());
    let (_fixture, state, db_path, _backups) =
        crate::commands::auth::test_helpers::make_state("plugin_export_unknown");
    *state.db.lock().unwrap() =
        Some(crate::db::create_database(&db_path, "test".to_string()).unwrap());
    let session = state.db.lock().unwrap().as_ref().unwrap().session_id();
    let job = Arc::default();
    let result = run_import_plugin_inner(
        "nope",
        "unused",
        session,
        Unreadable::Refuse,
        &job,
        &state,
        &registry,
    );
    assert_eq!(result.unwrap_err(), "Import plugin 'nope' not found");

    let result = export_to("nope", Path::new("unused"), &Arc::new(state), &registry);
    assert_eq!(result.unwrap_err(), "Export plugin 'nope' not found");
}

/// Gives one entry, and then runs `then` before it ends.
struct OneEntryImporter(Box<dyn Fn() + Send + Sync>);

impl crate::plugin::ImportPlugin for OneEntryImporter {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "test:one".into(),
            ..Default::default()
        }
    }

    fn import(&self, _input: ImportReader, sink: EntrySink) -> Result<(), String> {
        sink.add(DiaryEntry {
            id: 0,
            date: "2024-02-02".into(),
            title: "Imported".into(),
            text: "<p>body</p>".into(),
            word_count: 1,
            date_created: "2024-02-02T00:00:00Z".into(),
            date_updated: "2024-02-02T00:00:00Z".into(),
            metadata: None,
            locked: false,
        })?;
        (self.0)();
        Ok(())
    }
}

/// Imports one entry into a journal that has one entry. `before` runs after the frontend
/// read the session, and `during` after the entry was read. Returns the result and the
/// number of entries then.
fn import_with(
    before: impl FnOnce(&DiaryState, &Path, &Path),
    during: impl Fn(&DiaryState) + Send + Sync + 'static,
) -> (Result<ImportResult, String>, usize) {
    let (_fixture, state, _db_path, backups) =
        crate::commands::auth::test_helpers::make_state("import_session");
    let state = Arc::new(state);
    let journal = journal_with_attachment(b"A");
    *state.db.lock().unwrap() = Some(open(journal.path(), &backups));
    let session = state.db.lock().unwrap().as_ref().unwrap().session_id();
    let job = state.jobs.begin("1".into()).unwrap();
    before(&state, journal.path(), &backups);
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut registry = PluginRegistry::new();
    let shared = Arc::clone(&state);
    registry.register_importer(Box::new(OneEntryImporter(Box::new(move || {
        during(&shared)
    }))));
    let result = run_import_plugin_inner(
        "test:one",
        file.path().to_str().unwrap(),
        session,
        Unreadable::Refuse,
        &job.control,
        &state,
        &Mutex::new(registry),
    );
    *state.db.lock().unwrap() = None;
    let db = open(journal.path(), &backups);
    (result, crate::db::get_all_entries(&db).unwrap().len())
}

#[test]
fn test_import_stores_the_entries_in_the_open_journal() {
    let (result, count) = import_with(|_, _, _| {}, |_| {});
    assert_eq!(result.unwrap().entries_imported, 1);
    assert_eq!(count, 2);
}

#[test]
fn test_import_refuses_another_session() {
    // The same file again is also another session.
    let (result, count) = import_with(
        |state, journal, backups| {
            *state.db.lock().unwrap() = None;
            *state.db.lock().unwrap() = Some(open(journal, backups));
        },
        |_| {},
    );
    assert_eq!(result.unwrap_err(), ERR_IMPORT_JOURNAL_CHANGED);
    assert_eq!(count, 1);

    let locked = |state: &DiaryState, _: &Path, _: &Path| *state.db.lock().unwrap() = None;
    let (result, count) = import_with(locked, |_| {});
    assert_eq!(result.unwrap_err(), "Journal must be unlocked");
    assert_eq!(count, 1);
}

#[test]
fn test_a_lock_before_or_during_an_import_stores_nothing() {
    let lock = |state: &DiaryState| {
        assert!(crate::commands::auth::lock_diary_inner(state).unwrap());
    };
    let (result, count) = import_with(|state, _, _| lock(state), |_| {});
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    assert_eq!(count, 1);

    // Waits until the storing thread gave the journal back.
    let (result, count) = import_with(|_, _, _| {}, lock);
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    assert_eq!(count, 1);
}

fn import_script(version: &str) -> String {
    format!(
        "// @id: mine\n// @name: Mine\n// @type: import\n// @version: {version}\n\
         fn parse(content) {{ [] }}"
    )
}

/// An empty plugins folder with its store and registry.
fn empty_store() -> (tempfile::TempDir, PluginStore, Mutex<PluginRegistry>) {
    let root = tempfile::tempdir().unwrap();
    let store = PluginStore::new(root.path().join("plugins"));
    let registry = Mutex::new(store.build_registry());
    (root, store, registry)
}

fn version_of(registry: &Mutex<PluginRegistry>, id: &str) -> Option<String> {
    let plugin = lock_registry(registry).find_importer(id)?;
    plugin.info().version
}

#[test]
fn test_reveal_target_is_inside_the_folder() {
    let (_root, store, _registry) = empty_store();
    // The user can delete the folder while the app runs.
    std::fs::remove_dir_all(&store.dir).unwrap();
    let target = store.reveal_target().unwrap();
    assert!(target.is_file());
    assert_eq!(target.parent(), Some(store.dir.as_path()));
}

#[test]
fn test_reveal_target_fails_without_a_folder() {
    let (_root, store, _registry) = empty_store();
    std::fs::remove_dir_all(&store.dir).unwrap();
    std::fs::write(&store.dir, "a file in place of the folder").unwrap();
    assert_eq!(store.reveal_target().unwrap_err(), FOLDER_NOT_OPENED);
}

#[test]
fn test_reload_install_and_remove_replace_the_registry() {
    let (root, store, registry) = empty_store();
    let file = store.dir.join("mine.rhai");

    std::fs::write(&file, import_script("1")).unwrap();
    assert_eq!(version_of(&registry, "rhai:mine"), None);
    store.reload(&registry).unwrap();
    assert_eq!(version_of(&registry, "rhai:mine").as_deref(), Some("1"));

    let download = root.path().join("download.rhai");
    std::fs::write(&download, import_script("2")).unwrap();
    let print = store.inspect(&download).unwrap().fingerprint;
    assert_eq!(
        store
            .install(&registry, &download, &print, false)
            .unwrap_err(),
        "A plugin with this ID is already installed"
    );
    store.install(&registry, &download, &print, true).unwrap();
    assert_eq!(version_of(&registry, "rhai:mine").as_deref(), Some("2"));

    let overview = store.remove(&registry, "rhai:mine").unwrap();
    assert!(lock_registry(&registry)
        .find_importer("rhai:mine")
        .is_none());
    assert!(overview.plugins.iter().all(|p| p.info.builtin));

    assert_eq!(
        store.remove(&registry, "builtin:json").unwrap_err(),
        "Built-in plugins cannot be removed"
    );
    assert_eq!(
        store.inspect(&root.path().join("notes.txt")).unwrap_err(),
        "A plugin must be a .rhai file"
    );
}

#[test]
fn test_overview_reports_a_script_that_does_not_load() {
    let (_root, store, registry) = empty_store();
    std::fs::write(store.dir.join("bad.rhai"), "// @name: Bad").unwrap();

    let overview = store.reload(&registry).unwrap();

    let json = serde_json::to_value(&overview).unwrap();
    assert_eq!(
        json["failures"],
        serde_json::json!([{
            "id": "rhai:bad",
            "file_name": "bad.rhai",
            "reason": { "code": "missing_type" }
        }])
    );
    assert_eq!(json["plugins"][0]["type"], "import");
}

#[test]
fn test_a_failed_change_still_loads_the_folder() {
    let (_root, store, registry) = empty_store();
    let result = store.change(&registry, |dir| {
        std::fs::write(dir.join("mine.rhai"), import_script("1")).unwrap();
        Err(PluginError::NotInstalled)
    });
    assert_eq!(result.unwrap_err(), "This plugin is not installed");
    assert!(version_of(&registry, "rhai:mine").is_some());
}

/// An importer that reports its start and then waits for a permission to finish.
struct SlowImporter {
    started: std::sync::mpsc::SyncSender<()>,
    finish: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl crate::plugin::ImportPlugin for SlowImporter {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "test:slow".into(),
            ..Default::default()
        }
    }

    fn import(&self, _input: ImportReader, _sink: EntrySink) -> Result<(), String> {
        self.started.send(()).unwrap();
        let wait = std::time::Duration::from_secs(20);
        let finish = self.finish.lock().unwrap().recv_timeout(wait);
        finish.map_err(|e| e.to_string())
    }
}

#[test]
fn test_a_running_plugin_does_not_block_a_reload() {
    let (_root, store, _) = empty_store();
    let (started, has_started) = std::sync::mpsc::sync_channel(1);
    let (finish, may_finish) = std::sync::mpsc::sync_channel(1);
    let mut registry = PluginRegistry::new();
    registry.register_importer(Box::new(SlowImporter {
        started,
        finish: Mutex::new(may_finish),
    }));
    let registry = Mutex::new(registry);
    let (_fixture, state, db_path, _backups) =
        crate::commands::auth::test_helpers::make_state("plugin_reload");
    let db = crate::db::create_database(&db_path, "test".to_string()).unwrap();
    let session = db.session_id();
    *state.db.lock().unwrap() = Some(db);
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_str().unwrap();

    std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            let job = Arc::default();
            run_import_plugin_inner(
                "test:slow",
                path,
                session,
                Unreadable::Refuse,
                &job,
                &state,
                &registry,
            )
        });
        has_started.recv().unwrap();

        // With the registry lock held during the run, this waits until the run fails.
        store.reload(&registry).unwrap();
        assert!(lock_registry(&registry)
            .find_importer("test:slow")
            .is_none());

        finish.send(()).unwrap();
        assert_eq!(run.join().unwrap().unwrap(), ImportResult::default());
    });
}
