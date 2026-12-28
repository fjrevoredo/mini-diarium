use super::*;
use crate::db::{create_database, insert_entry_with_images, open_database};
use crate::export::test_support::{entry, journal, OpenJournal};
use crate::job::ERR_CANCELLED;
use crate::plugin::builtins::{JsonExporter, MarkdownExporter, MarkdownInlineExporter};
use crate::plugin::PluginInfo;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::fs;
use std::path::PathBuf;

/// Runs a closure as an exporter.
struct Custom<F>(F);

impl<F: Fn(ExportHandle) -> Result<(), String> + Send + Sync> ExportPlugin for Custom<F> {
    fn info(&self) -> PluginInfo {
        PluginInfo::default()
    }

    fn export(&self, handle: ExportHandle) -> Result<(), String> {
        (self.0)(handle)
    }
}

struct Setup {
    dir: tempfile::TempDir,
    journal: Arc<OpenJournal>,
    job: Arc<JobControl>,
}

const OLD: &str = "the export of last week";

impl Setup {
    /// The folder has an older export with one picture, and a file of the user in `assets`.
    fn new() -> Self {
        let setup = Self::without_files();
        fs::write(setup.file(), OLD).unwrap();
        fs::create_dir(setup.path("assets")).unwrap();
        fs::write(setup.path("assets/image-1.png"), OLD).unwrap();
        fs::write(setup.path("assets/mine.txt"), "mine").unwrap();
        setup
    }

    fn without_files() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            journal: OpenJournal::new(journal()),
            job: Arc::default(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn file(&self) -> PathBuf {
        self.path("export")
    }

    fn run(&self, plugin: &dyn ExportPlugin) -> Result<usize, String> {
        self.run_range(plugin, None, None)
    }

    fn run_range(
        &self,
        plugin: &dyn ExportPlugin,
        date_from: Option<&str>,
        date_to: Option<&str>,
    ) -> Result<usize, String> {
        let file = self.file();
        let request = ExportRequest {
            file: &file,
            date_from,
            date_to,
        };
        let (journal, job) = (self.journal.clone(), Arc::clone(&self.job));
        run_export(plugin, &request, journal, job)
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(folder))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn assert_unchanged(&self) {
        assert_eq!(self.names("."), ["assets", "export"]);
        assert_eq!(self.names("assets"), ["image-1.png", "mine.txt"]);
        assert_eq!(self.text(), OLD);
        let picture = fs::read_to_string(self.path("assets/image-1.png")).unwrap();
        assert_eq!(picture, OLD);
    }
}

/// Without the time and the version, which differ between two runs.
fn without_stamp(json: &str) -> String {
    let kept = |line: &&str| !line.contains("\"exportedAt\"") && !line.contains("\"version\"");
    json.lines().filter(kept).collect::<Vec<_>>().join("\n")
}

/// A golden file. They were written by the exporters of version 0.10, which built the complete
/// text in memory. Without `\r`, because Git can add it on Windows.
macro_rules! golden {
    ($name:literal) => {
        include_str!(concat!("../golden/", $name)).replace("\r\n", "\n")
    };
}

type Range = (Option<&'static str>, Option<&'static str>);
const ALL: Range = (None, None);
const RANGE: Range = (Some("2024-01-05"), Some("2024-02-01"));

#[test]
fn json_is_the_same_as_before() {
    for ((from, to), count, expected) in [
        (ALL, 5, golden!("all.json")),
        (RANGE, 4, golden!("range.json")),
    ] {
        let setup = Setup::without_files();
        assert_eq!(setup.run_range(&JsonExporter, from, to), Ok(count));
        assert_eq!(without_stamp(&setup.text()), without_stamp(&expected));
        assert!(setup.text().contains(r#""exportedAt": "2"#));
        assert_eq!(setup.names("."), ["export"]);
        let progress = setup.job.progress();
        assert_eq!(progress.entries_done, count as u64);
        assert_eq!(progress.entries_total, count as u64);
    }
}

#[test]
fn markdown_is_the_same_as_before() {
    for ((from, to), expected, assets) in [
        (ALL, golden!("all.md"), golden!("all-assets.txt")),
        (RANGE, golden!("range.md"), golden!("range-assets.txt")),
    ] {
        let setup = Setup::without_files();
        setup.run_range(&MarkdownExporter, from, to).unwrap();
        assert_eq!(setup.text(), expected);
        let mut assets: Vec<_> = assets
            .lines()
            .map(|line| line.split_once(' ').unwrap())
            .collect();
        assets.sort();
        let names: Vec<_> = assets.iter().map(|(name, _)| *name).collect();
        assert_eq!(setup.names("assets"), names);
        for (name, content) in assets {
            let written = fs::read(setup.path("assets").join(name)).unwrap();
            assert_eq!(STANDARD.encode(written), content, "{name}");
        }
        assert_eq!(setup.names("."), ["assets", "export"]);
    }
}

#[test]
fn markdown_with_inline_pictures_is_the_same_as_before() {
    for ((from, to), expected) in [
        (ALL, golden!("all-inline.md")),
        (RANGE, golden!("range-inline.md")),
    ] {
        let setup = Setup::without_files();
        setup.run_range(&MarkdownInlineExporter, from, to).unwrap();
        assert_eq!(setup.text(), expected);
        assert_eq!(setup.names("."), ["export"]);
    }
}

#[test]
fn an_empty_journal_gives_a_complete_file() {
    let setup = Setup {
        journal: OpenJournal::new(crate::db::test_journal()),
        ..Setup::without_files()
    };
    assert_eq!(setup.run(&JsonExporter), Ok(0));
    let json: serde_json::Value = serde_json::from_str(&setup.text()).unwrap();
    assert_eq!(json["entries"], serde_json::json!([]));
    assert_eq!(setup.run(&MarkdownExporter), Ok(0));
    assert_eq!(setup.text(), "# Fenmark\n");
    assert_eq!(setup.names("."), ["export"], "no assets folder");
}

#[test]
fn an_exported_json_file_can_be_imported() {
    use crate::import::{ImportRun, Unreadable};
    use crate::plugin::builtins::MiniDiaryImporter;

    let setup = Setup::without_files();
    setup.run(&JsonExporter).unwrap();
    let target = crate::db::test_journal();
    let run = ImportRun::start(Arc::new(MiniDiaryImporter), &setup.file(), Arc::default()).unwrap();
    let result = run.store(&target, Unreadable::Refuse).unwrap();
    // One entry of the journal has no title and no text.
    assert_eq!((result.entries_imported, result.entries_skipped), (4, 1));

    let content = |db: &DatabaseConnection| {
        let mut tags = crate::db::get_tags_names_map(db).unwrap();
        let entries = crate::db::get_all_entries(db).unwrap();
        let entries = crate::db::resolve_image_refs_in_entries(db, entries).unwrap();
        let mut list: Vec<_> = entries
            .into_iter()
            .filter(|e| !e.title.is_empty() || !e.text.is_empty())
            // An export has no attachment files, so the import removes the references.
            .map(|e| {
                let text = crate::db::strip_attachment_refs(&e.text);
                (e.date, e.title, text, tags.remove(&e.id))
            })
            .collect();
        list.sort();
        list
    };
    let imported = content(&target);
    assert!(imported.iter().any(|(_, _, _, tags)| tags.is_some()));
    assert_eq!(imported, content(&setup.journal.db.lock().unwrap()));
}

/// Reads one entry, runs `then`, and continues with the Markdown export.
fn after_one_entry(
    then: impl Fn(&ExportHandle) + Send + Sync,
) -> Custom<impl Fn(ExportHandle) -> Result<(), String> + Send + Sync> {
    Custom(move |handle: ExportHandle| {
        handle.write("start")?;
        handle.next_entry()?;
        then(&handle);
        MarkdownExporter.export(handle)
    })
}

#[test]
fn a_cancel_leaves_the_older_files() {
    let setup = Setup::new();
    let job = Arc::clone(&setup.job);
    let result = setup.run(&after_one_entry(|_| {
        job.cancel();
    }));
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    setup.assert_unchanged();

    let setup = Setup::new();
    setup.job.cancel();
    assert_eq!(setup.run(&JsonExporter).unwrap_err(), ERR_CANCELLED);
    setup.assert_unchanged();
}

#[test]
fn a_cancel_after_the_last_entry_leaves_the_older_files() {
    let setup = Setup::new();
    let job = Arc::clone(&setup.job);
    let result = setup.run(&Custom(|handle: ExportHandle| {
        MarkdownExporter.export(handle)?;
        assert_eq!(setup.names(".").len(), 4, "the temporary file and folder");
        job.cancel();
        Ok(())
    }));
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    setup.assert_unchanged();
}

/// A journal that is no longer open after `reads` steps, as after a lock.
struct Locked {
    journal: Arc<OpenJournal>,
    reads: std::sync::atomic::AtomicUsize,
    job: Option<Arc<JobControl>>,
}

impl ExportJournal for Locked {
    fn with_journal(
        &self,
        step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
    ) -> Result<(), String> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.reads.fetch_sub(1, SeqCst) > 1 {
            return self.journal.with_journal(step);
        }
        if let Some(job) = &self.job {
            job.cancel();
        }
        Err("Journal must be unlocked".to_string())
    }

    fn check_destination(&self, _path: &Path) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn a_lock_is_reported_as_a_cancel_and_leaves_the_older_files() {
    for (cancels, expected) in [(true, ERR_CANCELLED), (false, "Journal must be unlocked")] {
        for reads in 1..=8 {
            let setup = Setup::new();
            let locked = Locked {
                journal: setup.journal.clone(),
                reads: reads.into(),
                job: cancels.then(|| Arc::clone(&setup.job)),
            };
            let file = setup.file();
            let request = ExportRequest {
                file: &file,
                date_from: None,
                date_to: None,
            };
            let job = Arc::clone(&setup.job);
            let result = run_export(&MarkdownExporter, &request, Arc::new(locked), job);
            assert_eq!(result.unwrap_err(), expected);
            setup.assert_unchanged();
        }
    }
}

#[test]
fn the_disk_reserve_ends_the_export() {
    use crate::disk::{DiskGuard, ERR_DISK_SPACE};
    let run = |setup: &Setup, free: Option<u64>, only_assets: bool| {
        let file = setup.file();
        let request = ExportRequest {
            file: &file,
            date_from: None,
            date_to: None,
        };
        let count = std::sync::atomic::AtomicUsize::new(0);
        let watch: WatchDisk = Box::new(move |path| {
            // The first guard is for the file, the second for the folder with the pictures.
            let first = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
            let free = if first && only_assets { None } else { free };
            DiskGuard::with_source(path, Box::new(move |_| free))
        });
        let (journal, job) = (setup.journal.clone(), Arc::clone(&setup.job));
        run_export_with(&MarkdownExporter, &request, journal, job, watch)
    };
    for only_assets in [false, true] {
        let setup = Setup::new();
        let result = run(&setup, Some(1024 * 1024), only_assets);
        assert_eq!(result.unwrap_err(), ERR_DISK_SPACE);
        setup.assert_unchanged();
    }
    let setup = Setup::new();
    assert_eq!(
        run(&setup, None, false),
        Ok(5),
        "an unknown space does not block"
    );
}

#[test]
fn a_write_error_leaves_the_older_files_also_if_the_exporter_ignores_it() {
    for ignore in [false, true] {
        let setup = Setup::new();
        let result = setup.run(&Custom(move |handle: ExportHandle| {
            handle.with_output(|output| {
                output.break_file();
                Ok(())
            })?;
            let result = MarkdownExporter.export(handle);
            assert!(result.is_err());
            if ignore {
                return Ok(());
            }
            result
        }));
        let error = result.unwrap_err();
        assert!(error.starts_with("Failed to write file: "), "{error}");
        setup.assert_unchanged();
    }
}

#[test]
fn an_error_of_the_exporter_leaves_the_older_files() {
    let setup = Setup::new();
    let result = setup.run(&Custom(|handle: ExportHandle| {
        handle.write("part")?;
        Err("own error".to_string())
    }));
    assert_eq!(result.unwrap_err(), "own error");
    setup.assert_unchanged();
}

#[test]
fn a_handle_that_outlives_the_export_cannot_write() {
    let setup = Setup::without_files();
    let kept = Mutex::new(None);
    setup
        .run(&Custom(|handle: ExportHandle| {
            *kept.lock().unwrap() = Some(handle.clone());
            handle.write("complete")
        }))
        .unwrap();
    let handle = kept.lock().unwrap().take().unwrap();
    assert!(handle.write("more").is_err());
    assert_eq!(setup.text(), "complete");
}

#[test]
fn each_change_of_the_journal_ends_the_export() {
    let backups = tempfile::tempdir().unwrap();
    let snapshot = journal();
    type Change<'a> = Box<dyn Fn(&DatabaseConnection) + Send + Sync + 'a>;
    let snapshot = Mutex::new(snapshot);
    let changes: Vec<(&str, Change)> = vec![
        (
            "a changed entry",
            Box::new(|db| {
                let mut entry = crate::db::get_entry_by_id(db, 1).unwrap().unwrap();
                entry.title = "Changed".into();
                crate::db::update_entry(db, &entry).unwrap();
            }),
        ),
        (
            "a deleted entry",
            Box::new(|db| {
                crate::db::delete_entry_by_id(db, 1).unwrap();
            }),
        ),
        (
            "a tag",
            Box::new(|db| {
                let tag = crate::db::create_tag(db, "new").unwrap();
                crate::db::add_tag_to_entry(db, 1, tag.id).unwrap();
            }),
        ),
        (
            "an attachment",
            Box::new(|db| {
                crate::db::add_attachment_to_entry(db, 1, "new.txt", b"new").unwrap();
            }),
        ),
        (
            "entries from a backup",
            Box::new(|db| {
                let snapshot = snapshot.lock().unwrap();
                let outcome =
                    crate::backup::restore_entries_from_snapshot(db, &snapshot, &[2]).unwrap();
                assert_eq!(outcome.restored_ids, [2]);
            }),
        ),
    ];
    for (what, change) in changes {
        let setup = Setup::new();
        let result = setup.run(&after_one_entry(|_| {
            change(&setup.journal.db.lock().unwrap());
        }));
        assert_eq!(result.unwrap_err(), ERR_JOURNAL_CHANGED, "{what}");
        setup.assert_unchanged();
    }

    // Another connection to the same file.
    let path = backups.path().join("diary.db");
    let path = path.to_str().unwrap();
    let db = create_database(path, "test".to_string()).unwrap();
    for day in ["2024-01-01", "2024-01-02"] {
        insert_entry_with_images(&db, &entry(day, "t", "x")).unwrap();
    }
    let other = open_database(path, "test".to_string(), backups.path()).unwrap();
    let other = Mutex::new(other);
    let setup = Setup {
        journal: OpenJournal::new(db),
        ..Setup::new()
    };
    let result = setup.run(&after_one_entry(|_| {
        crate::db::create_tag(&other.lock().unwrap(), "new").unwrap();
    }));
    assert_eq!(result.unwrap_err(), ERR_JOURNAL_CHANGED);
    setup.assert_unchanged();
}

#[test]
fn a_backup_of_the_journal_does_not_end_the_export() {
    let setup = Setup::new();
    let copy = tempfile::tempdir().unwrap();
    let copy = copy.path().join("copy.db");
    let result = setup.run(&after_one_entry(|_| {
        let db = setup.journal.db.lock().unwrap();
        let copy = copy.to_str().unwrap();
        db.conn().execute("VACUUM INTO ?1", [copy]).unwrap();
        crate::db::get_all_entries(&db).unwrap();
    }));
    assert_eq!(result, Ok(5));
    assert!(copy.exists());
}

#[test]
fn a_refused_destination_leaves_the_older_files() {
    for refused in ["export", "incomplete", "assets", "attachment-3"] {
        let setup = Setup::new();
        *setup.journal.refused.lock().unwrap() = Some(refused);
        let result = setup.run(&MarkdownExporter);
        assert_eq!(result.unwrap_err(), "refused", "{refused}");
        setup.assert_unchanged();
    }
    // The path is safe at the start and not at the end.
    let setup = Setup::new();
    let result = setup.run(&Custom(|handle: ExportHandle| {
        handle.write("text")?;
        *setup.journal.refused.lock().unwrap() = Some("export");
        Ok(())
    }));
    assert_eq!(result.unwrap_err(), "refused");
    setup.assert_unchanged();
}

#[test]
fn other_files_in_the_assets_folder_stay() {
    let setup = Setup::new();
    assert_eq!(setup.run(&MarkdownExporter), Ok(5));
    assert!(setup.names("assets").contains(&"mine.txt".to_string()));
    assert_eq!(fs::read(setup.path("assets/mine.txt")).unwrap(), b"mine");
    let picture = fs::read(setup.path("assets/image-1.png")).unwrap();
    assert!(picture.starts_with(b"\x89PNG"));
    assert_eq!(setup.names("."), ["assets", "export"]);
}

#[test]
fn an_error_while_files_are_replaced_is_reported() {
    let setup = Setup::new();
    // A file cannot replace a folder.
    fs::create_dir(setup.path("assets/image-2.png")).unwrap();
    let error = setup.run(&MarkdownExporter).unwrap_err();
    let start = "The export replaced 2 of 6 files in the assets folder and then failed: ";
    assert!(error.starts_with(start), "{error}");
    assert_eq!(setup.text(), OLD, "the file itself comes last");
    assert_eq!(setup.names("."), ["assets", "export"]);
}

#[test]
fn a_folder_or_a_read_only_file_is_refused_at_the_start() {
    let setup = Setup::without_files();
    fs::create_dir(setup.file()).unwrap();
    let unused = Custom(|_| panic!("the exporter must not run"));
    assert!(setup.run(&unused).is_err());

    let setup = Setup::new();
    let mut permissions = fs::metadata(setup.file()).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(setup.file(), permissions).unwrap();
    assert!(setup.run(&unused).is_err());
    setup.assert_unchanged();
    #[cfg(windows)]
    {
        // Windows cannot delete the folder of the test otherwise.
        let mut permissions = fs::metadata(setup.file()).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false, reason = "only on Windows")]
        permissions.set_readonly(false);
        fs::set_permissions(setup.file(), permissions).unwrap();
    }
}

#[test]
fn a_missing_folder_is_an_error() {
    let setup = Setup::without_files();
    let file = setup.path("missing/export");
    let request = ExportRequest {
        file: &file,
        date_from: None,
        date_to: None,
    };
    let (journal, job) = (setup.journal.clone(), Arc::clone(&setup.job));
    let error = run_export(&JsonExporter, &request, journal, job).unwrap_err();
    assert!(error.starts_with("Failed to write file: "), "{error}");
}

#[cfg(unix)]
#[test]
fn a_link_stays_and_the_files_are_private() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;

    let setup = Setup::without_files();
    setup.run(&MarkdownExporter).unwrap();
    assert_eq!(mode(setup.file()), 0o600);
    assert_eq!(mode(setup.path("assets/image-1.png")), 0o600);

    let setup = Setup::without_files();
    fs::create_dir(setup.path("real")).unwrap();
    fs::write(setup.path("real/file"), OLD).unwrap();
    fs::set_permissions(setup.path("real/file"), PermissionsExt::from_mode(0o640)).unwrap();
    symlink(setup.path("real/file"), setup.file()).unwrap();
    setup.run(&MarkdownExporter).unwrap();
    assert!(fs::symlink_metadata(setup.file()).unwrap().is_symlink());
    assert!(setup.text().starts_with("# Fenmark"));
    assert_eq!(mode(setup.path("real/file")), 0o640);
    assert_eq!(setup.names("real"), ["file"]);
    assert_eq!(setup.names("."), ["assets", "export", "real"]);
}

#[test]
fn every_format_exports_only_the_selected_entries() {
    use crate::db::queries::{add_tag_to_entry, create_tag, insert_entry, DiaryEntry};
    let plugins: [&dyn ExportPlugin; 3] =
        [&JsonExporter, &MarkdownExporter, &MarkdownInlineExporter];
    for plugin in plugins {
        let db = crate::db::test_journal();
        let tag = create_tag(&db, "trip").unwrap().id;
        for (title, date, tagged) in [
            ("Chosen one", "2024-01-10", true),
            ("Other tag", "2024-01-10", false),
            ("Other day", "2024-02-10", true),
            ("Chosen two", "2024-03-10", true),
        ] {
            let entry = DiaryEntry {
                id: 0,
                date: date.into(),
                title: title.into(),
                text: "<p>Text</p>".into(),
                word_count: 1,
                date_created: "2024-01-01T12:00:00Z".into(),
                date_updated: "2024-01-01T12:00:00Z".into(),
                metadata: None,
                locked: false,
            };
            let id = insert_entry(&db, &entry).unwrap();
            if tagged {
                add_tag_to_entry(&db, id, tag).unwrap();
            }
        }
        let filter = EntryFilter {
            dates: Some(vec!["2024-01-10".into(), "2024-03-10".into()]),
            tag_ids: Some(vec![tag]),
            ..EntryFilter::default()
        };
        let setup = Setup {
            dir: tempfile::tempdir().unwrap(),
            journal: OpenJournal::new(db),
            job: Arc::default(),
        };
        let (file, job) = (setup.file(), Arc::clone(&setup.job));
        let count = run_filtered_export(plugin, &file, &filter, setup.journal.clone(), job);
        assert_eq!(count, Ok(2));
        let text = setup.text();
        assert!(text.contains("Chosen one") && text.contains("Chosen two"));
        assert!(!text.contains("Other"), "{text}");
    }
}

#[test]
fn a_filter_without_a_match_leaves_the_older_files() {
    let setup = Setup::new();
    let result = setup.run_range(&MarkdownExporter, Some("1999-01-01"), Some("1999-12-31"));
    assert_eq!(result.unwrap_err(), crate::db::ERR_NO_ENTRIES_MATCH);
    setup.assert_unchanged();
}
