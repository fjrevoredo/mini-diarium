use super::*;
use crate::db::{get_all_entries, insert_entry_with_images, test_journal};
use crate::plugin::PluginInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// More than the poll interval, for a busy test machine.
const BOUND: Duration = Duration::from_secs(5);
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

type Body = dyn Fn(EntrySink) -> Result<(), String> + Send + Sync;

struct TestImporter(Box<Body>);

impl ImportPlugin for TestImporter {
    fn info(&self) -> PluginInfo {
        PluginInfo::default()
    }

    fn import(&self, _input: ImportReader, sink: EntrySink) -> Result<(), String> {
        (self.0)(sink)
    }
}

fn entry(title: &str, text: &str) -> DiaryEntry {
    DiaryEntry {
        id: 0,
        date: "2024-01-05".into(),
        title: title.into(),
        text: text.into(),
        word_count: 0,
        date_created: "2024-01-05T00:00:00Z".into(),
        date_updated: "2024-01-05T00:00:00Z".into(),
        metadata: None,
        locked: false,
    }
}

fn picture(data: &str) -> DiaryEntry {
    entry(
        "Picture",
        &format!(r#"<p><img src="data:image/png;base64,{data}" alt=""></p>"#),
    )
}

struct Fixture {
    db: DatabaseConnection,
    job: Arc<JobControl>,
    file: tempfile::NamedTempFile,
}

impl Fixture {
    /// A journal with one entry and one picture.
    fn new() -> Self {
        let db = test_journal();
        insert_entry_with_images(&db, &picture(PNG)).unwrap();
        Self {
            db,
            job: Arc::default(),
            file: tempfile::NamedTempFile::new().unwrap(),
        }
    }

    fn start(
        &self,
        body: impl Fn(EntrySink) -> Result<(), String> + Send + Sync + 'static,
    ) -> ImportRun {
        let plugin = Arc::new(TestImporter(Box::new(body)));
        ImportRun::start(plugin, self.file.path(), Arc::clone(&self.job)).unwrap()
    }

    fn counts(&self) -> [i64; 4] {
        ["entries", "images", "entry_images", "tags"].map(|table| {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            self.db.conn().query_row(&sql, [], |r| r.get(0)).unwrap()
        })
    }

    /// Runs an import that must fail, and checks that it changed nothing, that its thread ended
    /// and that the journal can be written at once.
    fn fails(
        self,
        body: impl Fn(EntrySink) -> Result<(), String> + Send + Sync + 'static,
    ) -> String {
        self.fails_with(body, |run, db| run.store(db, Unreadable::Refuse))
    }

    fn fails_with(
        self,
        body: impl Fn(EntrySink) -> Result<(), String> + Send + Sync + 'static,
        store: impl FnOnce(&ImportRun, &DatabaseConnection) -> Result<ImportResult, String>,
    ) -> String {
        let before = self.counts();
        let run = self.start(body);
        let error = store(&run, &self.db).unwrap_err();
        assert!(self.db.conn().is_autocommit());
        assert_eq!(self.counts(), before);
        assert_eq!(
            run.reader_ended.recv_timeout(BOUND),
            Err(mpsc::RecvTimeoutError::Disconnected),
            "the reading thread must end"
        );
        insert_entry_with_images(&self.db, &entry("After", "text")).unwrap();
        error
    }
}

#[test]
fn entries_are_stored_in_order_and_blank_ones_are_counted() {
    let f = Fixture::new();
    let run = f.start(|sink| {
        for i in 0..50 {
            sink.add(entry(&format!("E{i}"), "<p>a</p>"))?;
            sink.add(entry(" ", "<script>x</script>"))?;
        }
        Ok(())
    });
    let expected = ImportResult {
        entries_imported: 50,
        entries_skipped: 50,
        pictures_skipped: Vec::new(),
    };
    assert_eq!(run.store(&f.db, Unreadable::Refuse).unwrap(), expected);
    assert_eq!(f.job.progress().entries_done, 50);
    let titles: Vec<_> = (0..50).map(|i| format!("E{i}")).collect();
    let mut stored = get_all_entries(&f.db).unwrap();
    stored.sort_by_key(|e| e.id);
    let stored: Vec<_> = stored.into_iter().skip(1).map(|e| e.title).collect();
    assert_eq!(stored, titles);
}

#[test]
fn a_disk_that_becomes_full_changes_nothing() {
    let mut reads = 0;
    let source = move |_: &Path| {
        reads += 1;
        Some(if reads < 2 { u64::MAX } else { 0 })
    };
    let error = Fixture::new().fails_with(
        |sink| {
            // Store real rows first. Cross the disk recheck boundary on the
            // rejected entry so the test need not encrypt megabytes of padding.
            sink.add(picture(PNG))?;
            sink.add(entry("E", "text"))?;
            sink.add(entry("Too large", &"a".repeat(8 * 1024 * 1024)))
        },
        |run, db| {
            let disk = DiskGuard::with_source(Path::new("a/b"), Box::new(source));
            run.store_with(db, Unreadable::Refuse, disk)
        },
    );
    assert_eq!(error, crate::disk::ERR_DISK_SPACE);
}

#[test]
fn an_importer_error_after_stored_entries_changes_nothing() {
    let error = Fixture::new().fails(|sink| {
        sink.add(picture(PNG))?;
        sink.add(entry("Good", "text"))?;
        Err("The file is broken".into())
    });
    assert_eq!(error, "The file is broken");
}

#[test]
fn a_panic_of_the_importer_changes_nothing() {
    let error = Fixture::new().fails(|sink| {
        sink.add(entry("Good", "text"))?;
        panic!("deliberately panicking in an importer for a test");
    });
    assert_eq!(error, ERR_READER_FAILED);
}

#[test]
fn a_refused_entry_ends_the_import_also_when_the_importer_ignores_it() {
    let error = Fixture::new().fails(|sink| {
        sink.add(entry("Good", "text"))?;
        let bad = DiaryEntry {
            date: "secret".into(),
            ..entry("Bad", "text")
        };
        let _ = sink.add(bad);
        let _ = sink.add(entry("Good", "text"));
        Ok(())
    });
    assert!(error.starts_with("Entry 2 of the import has an invalid date"));
}

#[test]
fn an_entry_over_the_limit_is_refused() {
    let error = Fixture::new().fails(|sink| sink.add(entry("", &"a".repeat(MAX_ENTRY_BYTES + 1))));
    assert!(error.starts_with("Entry 1 of the import is too large"));
}

#[test]
fn a_store_error_frees_an_importer_that_waits_for_the_full_queue() {
    // Valid Base64, but not a picture: storing it fails.
    let error = Fixture::new().fails(|sink| {
        sink.add(picture("bm90IGFuIGltYWdl"))?;
        let large = "a".repeat(QUEUE_BYTES);
        loop {
            sink.add(entry("Large", &large))?;
        }
    });
    assert!(!error.is_empty() && error != ERR_CANCELLED, "{error}");
}

#[test]
fn a_cancel_stops_an_importer_that_never_ends() {
    let f = Fixture::new();
    let job = Arc::clone(&f.job);
    let start = Instant::now();
    let error = f.fails(move |sink| {
        for i in 0.. {
            if i == 20 {
                job.cancel();
            }
            sink.add(entry("Endless", "text"))?;
        }
        Ok(())
    });
    assert_eq!(error, ERR_CANCELLED);
    assert!(start.elapsed() < BOUND);
}

#[test]
fn a_reader_that_hangs_does_not_hold_the_journal() {
    let f = Fixture::new();
    let release = Arc::new(AtomicBool::new(false));
    let hang = Arc::clone(&release);
    let run = f.start(move |sink| {
        sink.add(entry("Good", "text"))?;
        while !hang.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    });
    let job = Arc::clone(&f.job);
    let cancel = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        job.cancel();
        Instant::now()
    });
    assert_eq!(
        run.store(&f.db, Unreadable::Refuse).unwrap_err(),
        ERR_CANCELLED
    );
    let waited = cancel.join().unwrap().elapsed();
    assert!(waited < POLL * 10, "the journal was held for {waited:?}");
    let start = Instant::now();
    drop(run);
    assert!(start.elapsed() < READER_GRACE + BOUND);
    release.store(true, Ordering::SeqCst);
}

#[test]
fn a_cancel_after_the_commit_began_is_too_late() {
    let f = Fixture::new();
    let run = f.start(|sink| sink.add(entry("Good", "text")));
    assert_eq!(
        run.store(&f.db, Unreadable::Refuse)
            .unwrap()
            .entries_imported,
        1
    );
    assert!(!f.job.cancel());
}

#[test]
fn a_missing_file_is_an_error() {
    let f = Fixture::new();
    let plugin = Arc::new(TestImporter(Box::new(|_| Ok(()))));
    let missing = f.file.path().with_extension("missing");
    let run = ImportRun::start(plugin, &missing, Arc::default()).unwrap();
    let error = run.store(&f.db, Unreadable::Refuse).unwrap_err();
    assert!(error.starts_with("Cannot access file"), "{error}");
}

#[test]
fn a_large_entry_passes_the_queue_alone() {
    let f = Fixture::new();
    let run = f.start(|sink| {
        for _ in 0..3 {
            sink.add(entry("Large", &"a ".repeat(QUEUE_BYTES)))?;
        }
        Ok(())
    });
    assert_eq!(
        run.store(&f.db, Unreadable::Refuse)
            .unwrap()
            .entries_imported,
        3
    );
}

/// Each cannot be stored, for another reason.
fn unreadable_pictures() -> Vec<String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    // A BMP header that declares 60,000 x 60,000 pixels.
    let mut huge = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
    huge.extend(60_000u32.to_le_bytes());
    huge.extend(60_000u32.to_le_bytes());
    huge.extend([1, 0, 24, 0]);
    huge.extend([0; 24]);
    let mut damaged = STANDARD.decode(PNG).unwrap();
    damaged.truncate(45);
    [
        ("png", "%%%".to_string()),
        ("jpeg", PNG.to_string()),
        ("png", STANDARD.encode(damaged)),
        ("bmp", STANDARD.encode(huge)),
    ]
    .map(|(kind, data)| format!(r#"<img src="data:image/{kind};base64,{data}">"#))
    .into()
}

fn import_with_picture(bad: String) -> impl Fn(EntrySink) -> Result<(), String> {
    move |sink| {
        sink.add(entry("One", "text"))?;
        sink.add(entry(" ", ""))?;
        sink.add(entry(
            "Three",
            &format!(
                r#"<p>a</p><p><img src="data:image/png;base64,{PNG}"></p><p>b{bad}c</p><p>secret</p>"#
            ),
        ))?;
        sink.add(picture(PNG))
    }
}

#[test]
fn an_unreadable_picture_stops_the_import_and_names_its_position() {
    for bad in unreadable_pictures() {
        let error = Fixture::new().fails(import_with_picture(bad));
        let position = "Picture 2 of entry 3 (2024-01-05) of the import cannot be read. ";
        assert!(error.starts_with(position), "{error}");
        assert!(
            !error.contains("secret") && !error.contains("base64,"),
            "{error}"
        );
    }
}

#[test]
fn unreadable_pictures_can_be_left_out_with_a_note() {
    for bad in unreadable_pictures() {
        let f = Fixture::new();
        let run = f.start(import_with_picture(bad));
        let note = "Not <read>";
        let result = run.store(&f.db, Unreadable::LeaveOut { note }).unwrap();
        let expected = ImportResult {
            entries_imported: 3,
            entries_skipped: 1,
            pictures_skipped: vec![SkippedPicture {
                entry: 3,
                date: "2024-01-05".into(),
                picture: 2,
            }],
        };
        assert_eq!(result, expected);
        let stored = get_all_entries(&f.db).unwrap();
        let text = &stored.iter().find(|e| e.title == "Three").unwrap().text;
        assert_eq!(
            text,
            r#"<p>a</p><p><img src="image-id://1"></p><p>b<em>[Not &lt;read&gt;]</em>c</p><p>secret</p>"#
        );
        // The note is markup that the import itself also lets through.
        let cleaned = super::super::sanitize::sanitize_entry_html(text);
        assert!(
            cleaned.contains("<p>b<em>[Not &lt;read&gt;]</em>c</p>"),
            "{cleaned}"
        );
    }
}

#[test]
fn a_database_error_ends_an_import_that_leaves_out_pictures() {
    let f = Fixture::new();
    f.db.conn()
        .execute_batch(
            "CREATE TRIGGER fail_images BEFORE INSERT ON images
             BEGIN SELECT RAISE(ABORT, 'deliberate failure'); END;",
        )
        .unwrap();
    // Not the picture that is already stored.
    let new = {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        STANDARD.encode(png.into_inner())
    };
    let bad = unreadable_pictures().remove(0);
    let before = f.counts();
    let run = f.start(move |sink| {
        sink.add(entry("Bad", &bad))?;
        sink.add(picture(&new))
    });
    let error = run
        .store(&f.db, Unreadable::LeaveOut { note: "x" })
        .unwrap_err();
    assert!(error.contains("deliberate failure"), "{error}");
    assert_eq!(f.counts(), before);
}

#[test]
fn blank_and_cleaned_entries_go_through_the_import() {
    let journal = Fixture::new();
    let html = r#"<style>*{}</style><p onclick="x()">a<img src="https://e.example/a.png"></p>"#;
    let run = journal.start(move |sink| {
        sink.add(entry("HTML", html))?;
        sink.add(entry("", "<script>x</script>"))
    });
    let result = run.store(&journal.db, Unreadable::Refuse).unwrap();
    assert_eq!((result.entries_imported, result.entries_skipped), (1, 1));
    // The journal had an entry on this date already, and both stay.
    let entries = get_all_entries(&journal.db).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|e| e.text == "<p>a</p>"));
}

/// The numbers in these references name files of the journal that was exported.
#[test]
fn references_to_files_of_another_journal_are_removed() {
    let journal = Fixture::new();
    let image: i64 = journal
        .db
        .conn()
        .query_row("SELECT id FROM images", [], |row| row.get(0))
        .unwrap();
    let before = journal.counts();
    let text = format!(
        r#"<p>See <span data-attachment-ref="3"></span>here<img src="image-id://{image}" alt=""></p>"#
    );
    let run = journal.start(move |sink| sink.add(entry("Foreign", &text)));
    run.store(&journal.db, Unreadable::Refuse).unwrap();

    let entries = get_all_entries(&journal.db).unwrap();
    let imported = entries.iter().find(|e| e.title == "Foreign").unwrap();
    assert_eq!(imported.text, "<p>See here</p>");
    let [entries_before, images, links, tags] = before;
    assert_eq!(journal.counts(), [entries_before + 1, images, links, tags]);
}

fn tagged(title: &str, tags: &[&str]) -> ImportedEntry {
    ImportedEntry {
        entry: entry(title, "<p>a</p>"),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
    }
}

/// The tag names of each entry that has tags, by title.
fn tags_by_title(db: &DatabaseConnection) -> Vec<(String, Vec<String>)> {
    let mut names = crate::db::get_tags_names_map(db).unwrap();
    let entries = get_all_entries(db).unwrap().into_iter();
    let mut list: Vec<_> = entries
        .filter_map(|e| Some((e.title, names.remove(&e.id)?)))
        .collect();
    list.sort();
    list
}

#[test]
fn tags_are_created_once_and_used_again() {
    let f = Fixture::new();
    let work = create_tag(&f.db, "Work").unwrap();
    let run = f.start(|sink| {
        sink.add(tagged("A", &["work", " WORK ", "Über uns", ""]))?;
        sink.add(tagged("B", &["über uns", "  "]))?;
        sink.add(tagged("C", &[]))?;
        // A blank entry is left out, and its tag with it.
        let blank = entry("", "");
        sink.add(ImportedEntry {
            entry: blank,
            tags: vec!["unused".into()],
        })
    });
    run.store(&f.db, Unreadable::Refuse).unwrap();
    let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        tags_by_title(&f.db),
        [
            ("A".to_string(), names(&["Work", "Über uns"])),
            ("B".to_string(), names(&["Über uns"])),
        ]
    );
    let tags = crate::db::get_all_tags(&f.db).unwrap();
    assert_eq!(tags.len(), 2);
    assert!(tags.iter().any(|t| t.id == work.id && t.name == "Work"));
}

#[test]
fn a_failed_or_cancelled_import_leaves_no_tag() {
    let error = Fixture::new().fails(|sink| {
        sink.add(tagged("A", &["new"]))?;
        Err("late error".to_string())
    });
    assert_eq!(error, "late error");

    let f = Fixture::new();
    let job = Arc::clone(&f.job);
    let error = f.fails(move |sink| {
        sink.add(tagged("A", &["new"]))?;
        while job.progress().entries_done == 0 {
            sink.check()?;
            std::thread::yield_now();
        }
        job.cancel();
        Ok(())
    });
    assert_eq!(error, ERR_CANCELLED);
}

#[test]
fn tags_count_for_the_size_of_an_entry() {
    let error = Fixture::new().fails(|sink| {
        let mut item = tagged("A", &[]);
        item.tags = vec!["x".repeat(MAX_ENTRY_BYTES)];
        sink.add(item)
    });
    assert!(error.starts_with("Entry 1 of the import is too large"));
}

#[test]
fn built_in_formats_import_tags() {
    use crate::plugin::builtins::{DayOneJsonImporter, JrnlImporter, MiniDiaryImporter};

    let cases: [(Arc<dyn ImportPlugin>, &str); 3] = [
        (
            Arc::new(MiniDiaryImporter),
            r#"{"entries":[
                {"id":1,"date":"2024-01-01","title":"A","text":"","tags":["travel","work"]},
                {"id":2,"date":"2024-01-01","title":"B","text":"","tags":[]},
                {"id":3,"date":"2024-01-01","title":"C","text":"","tags":null},
                {"id":4,"date":"2024-01-01","title":"D","text":""}]}"#,
        ),
        (
            Arc::new(DayOneJsonImporter),
            r#"{"entries":[
                {"creationDate":"2024-01-01T10:00:00Z","text":"A","tags":["work","travel"]},
                {"creationDate":"2024-01-01T10:00:00Z","text":"B","tags":null},
                {"creationDate":"2024-01-01T10:00:00Z","text":"C"}]}"#,
        ),
        (
            Arc::new(JrnlImporter),
            r##"{"tags":{"@work":1,"#travel":1},"entries":[
                {"title":"A","body":"","date":"2024-01-01","time":"10:00","starred":false,
                 "tags":["@work","#travel","@"," "]},
                {"title":"B","body":"","date":"2024-01-01","time":"10:00","starred":false,
                 "tags":[]}]}"##,
        ),
    ];
    for (plugin, json) in cases {
        let f = Fixture::new();
        std::fs::write(f.file.path(), json).unwrap();
        let name = plugin.info().name;
        let run = ImportRun::start(plugin, f.file.path(), Arc::clone(&f.job)).unwrap();
        run.store(&f.db, Unreadable::Refuse).unwrap();
        let expected = vec!["travel".to_string(), "work".to_string()];
        assert_eq!(
            tags_by_title(&f.db),
            [("A".to_string(), expected)],
            "{name}"
        );
    }
}

#[test]
fn only_the_first_symbol_of_a_jrnl_tag_is_removed() {
    let f = Fixture::new();
    let json = r##"{"tags":{},"entries":[{"title":"A","body":"","date":"2024-01-01",
        "time":"10:00","starred":false,"tags":["@work","@#work"]}]}"##;
    std::fs::write(f.file.path(), json).unwrap();
    let plugin = Arc::new(crate::plugin::builtins::JrnlImporter);
    let run = ImportRun::start(plugin, f.file.path(), Arc::clone(&f.job)).unwrap();
    run.store(&f.db, Unreadable::Refuse).unwrap();
    let expected = vec!["#work".to_string(), "work".to_string()];
    assert_eq!(tags_by_title(&f.db), [("A".to_string(), expected)]);
}

#[test]
fn a_cancel_stops_a_long_list_of_tags() {
    let f = Fixture::new();
    f.job.cancel();
    let names = vec!["a".to_string()];
    let result = store_tags(&f.db, &f.job, 1, names, &mut HashMap::new());
    assert_eq!(result.unwrap_err(), ERR_CANCELLED);
    assert_eq!(f.counts()[3], 0);
}
