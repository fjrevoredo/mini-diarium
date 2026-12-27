use std::path::Path;
use std::sync::atomic::AtomicUsize;

use super::*;
use crate::backup::external::{
    catalog_overview, list_catalog, pending_count, prepare_store, CopyStatus, FolderWarning, RealIo,
};
use crate::backup::{self, SnapshotTrigger, StoreKind};
use crate::commands::auth::test_helpers::{make_state, TestFixture};
use crate::commands::auth::{
    backup_places, count_waiting_backups_inner, lock_diary_inner, perform_unlock,
    remove_registration, switch_journal_inner, validate_destination, DiaryState, UnlockMode,
};
use crate::commands::backup::*;
use crate::commands::backup_folder::{set_user_backups_folder_inner, FolderChanged};
use crate::commands::backup_inspect::{check_backup_credentials_inner, open_backup_readonly_inner};
use crate::commands::backup_triggers::{
    snapshot_after_unlock, snapshot_before_destructive, snapshot_detached,
    take_connection_and_snapshot,
};
use crate::commands::journal_recovery::{cancel_inner, finish_inner, prepare_inner};
use crate::config::{load_journals, save_journals, JournalConfig};
use crate::db::{get_all_entries, insert_entry, set_db_setting, test_password_journal, DiaryEntry};

const SHORT: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(60);
/// Longer than any step that does not wait for the folder.
const PATIENCE: Duration = Duration::from_secs(20);

/// Blocks one step on the folder until [`Hold::release`], as a disconnected share does.
#[derive(Default)]
struct Hold {
    step: Option<Step>,
    /// Whether a thread waits, and whether it may continue.
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Hold {
    fn at(step: Option<Step>) -> Arc<Self> {
        Arc::new(Self {
            step,
            ..Self::default()
        })
    }

    fn wait_until_held(&self) {
        let guard = self.state.lock().unwrap();
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, PATIENCE, |s| !s.0)
            .unwrap();
        assert!(guard.0, "nothing used the folder");
    }

    fn release(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }
}

impl StoreIo for Hold {
    fn before(&self, step: Step) -> io::Result<()> {
        if self.step.is_none_or(|s| s == step) {
            let mut guard = self.state.lock().unwrap();
            guard.0 = true;
            self.changed.notify_all();
            while !guard.1 {
                guard = self.changed.wait(guard).unwrap();
            }
        }
        Ok(())
    }
}

struct Journal {
    fixture: TestFixture,
    state: DiaryState,
    store: ExternalStore,
}

fn config(id: &str, dir: &Path, folder: Option<&Path>) -> JournalConfig {
    JournalConfig {
        id: id.into(),
        name: "Private name".into(),
        path: dir.to_str().unwrap().into(),
        db_filename: None,
        backups_folder: None,
        user_backups_dir: folder.map(|f| f.to_str().unwrap().into()),
        user_backups_enabled: None,
        auto_key: None,
        require_all_auth: None,
    }
}

fn entry(title: &str) -> DiaryEntry {
    DiaryEntry {
        id: 0,
        date: "2024-01-15".into(),
        title: title.into(),
        text: "body".into(),
        word_count: 1,
        date_created: "2024-01-15T00:00:00Z".into(),
        date_updated: "2024-01-15T00:00:00Z".into(),
        metadata: None,
        locked: false,
    }
}

/// Runs `work` and fails when it does not end, so a wait for a held folder is an error here
/// and not a test that never ends.
fn promptly<T: Send>(hold: &Hold, work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        scope.spawn(move || tx.send(work()));
        let result = rx.recv_timeout(PATIENCE);
        if result.is_err() {
            hold.release();
        }
        result.expect("waited for the backup folder")
    })
}

impl Journal {
    /// An open journal `test` with a store in `drive/`, and a second journal `other`.
    fn external() -> Self {
        let journal = Self::with_folder(true);
        prepare_store(&journal.store, false, &RealIo).unwrap();
        journal
    }

    fn with_folder(selected: bool) -> Self {
        let (fixture, state, db, user) = make_state("external");
        let root = fixture.path().to_owned();
        let drive = root.join("drive");
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        let journals = [
            config("test", &root, selected.then_some(drive.as_path())),
            config("other", &root.join("other"), None),
        ];
        save_journals(&state.app_data_dir, &journals, "test").unwrap();
        state
            .select_paths(db.clone(), user, Some("test".into()))
            .unwrap();
        let open = test_password_journal(&db);
        insert_entry(&open, &entry("First")).unwrap();
        *state.db.lock().unwrap() = Some(open);
        let store = ExternalStore::new(&state.app_data_dir, "test", &drive).unwrap();
        Self {
            fixture,
            state,
            store,
        }
    }

    fn drive(&self) -> &Path {
        self.store.selected()
    }

    fn go_offline(&self) {
        std::fs::rename(self.drive(), self.fixture.path().join("unplugged")).unwrap();
    }

    fn hold(&self, limit: Duration, step: Option<Step>) -> Arc<Hold> {
        let hold = Hold::at(step);
        self.state
            .external
            .set_test_io(limit, Some(Arc::clone(&hold) as _));
        hold
    }

    /// Lets every blocked thread end, and waits for that.
    fn let_go(&self, hold: Arc<Hold>) {
        self.state.external.set_test_io(LONG, None);
        hold.release();
        let start = Instant::now();
        while Arc::strong_count(&hold) > 1 {
            assert!(start.elapsed() < PATIENCE, "a blocked thread did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A backup that is in the selected folder.
    fn copied(&self) -> String {
        let made = create_backup_and_copy(&self.state).unwrap();
        assert!(!made.pending);
        assert!(self.store.dir().join(&made.snapshot.file_name).is_file());
        made.snapshot.file_name
    }

    fn write(&self, title: &str) {
        let db = self.state.db.lock().unwrap();
        insert_entry(db.as_ref().unwrap(), &entry(title)).unwrap();
    }

    fn titles(&self) -> Vec<String> {
        let db = self.state.db.lock().unwrap();
        let entries = get_all_entries(db.as_ref().expect("locked")).unwrap();
        entries.into_iter().map(|e| e.title).collect()
    }

    fn reopen(&self) {
        let mode = UnlockMode::Password(crate::db::fixture_password());
        perform_unlock(mode, &self.state).unwrap();
    }

    fn files(&self) -> Vec<String> {
        snapshots_in(&self.store.dir())
    }

    fn safety_copies(&self) -> usize {
        snapshots_in(&self.state.paths().unwrap().safety_backups).len()
    }

    fn change(&self, folder: Option<&Path>, move_existing: bool) -> Result<FolderChanged, String> {
        set_user_backups_folder_inner("test", folder, move_existing, false, &self.state)
    }
}

fn snapshots_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| backup::is_snapshot_file_name(n))
        .collect();
    names.sort();
    names
}

fn user(name: &str) -> BackupRef {
    BackupRef {
        journal_key: "test".into(),
        store: StoreKind::User,
        file_name: name.into(),
    }
}

// ── The copy worker ───────────────────────────────────────────────────────────────────

#[test]
fn held_copy_does_not_hold_journal_locks() {
    let j = Journal::external();
    let hold = j.hold(LONG, Some(Step::Copy));
    create_backup_now_inner(&j.state).unwrap();
    j.state.external.kick("test");
    hold.wait_until_held();

    promptly(&hold, || {
        assert!(j.state.backup_ops.try_lock().is_ok());
        assert!(j.state.db.try_lock().is_ok());
        assert!(j.state.paths.try_lock().is_ok());
        snapshot_before_destructive(&j.state, "test");
        assert_eq!(j.safety_copies(), 1);
        assert!(backup_overview(&j.state).unwrap().user.external.is_some());
        assert!(lock_diary_inner(&j.state).unwrap());
        j.reopen();
        assert!(lock_diary_inner(&j.state).unwrap());
        switch_journal_inner("other".into(), &j.state).unwrap();
    });
    j.let_go(hold);
}

#[test]
fn second_request_runs_once_more() {
    let j = Journal::external();
    let runs = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&runs);
    j.state.external.on_change(move |id| {
        assert_eq!(id, "test");
        count.fetch_add(1, Ordering::SeqCst);
    });
    let hold = j.hold(LONG, None);
    j.state.external.kick("test");
    hold.wait_until_held();
    j.state.external.kick("test");
    j.state.external.kick("test");
    j.let_go(hold);
    j.state.external.wait("test");
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[test]
fn old_epoch_worker_changes_nothing() {
    let j = Journal::external();
    create_backup_now_inner(&j.state).unwrap();
    let hold = j.hold(LONG, Some(Step::Copy));
    j.state.external.kick("test");
    hold.wait_until_held();
    let frozen = j.state.external.cancel("test");
    let catalog = j.store.local_dir().join("catalog.json");
    let before = std::fs::read(&catalog).unwrap();
    j.let_go(hold);
    assert_eq!(std::fs::read(&catalog).unwrap(), before);
    assert_eq!(j.files(), Vec::<String>::new());
    assert_eq!(pending_count(&j.store), 1);

    drop(frozen);
    j.state.external.wait("test");
    assert_eq!((j.files().len(), pending_count(&j.store)), (1, 0));
}

#[test]
fn a_copy_requested_during_a_change_starts_afterwards() {
    let j = Journal::external();
    create_backup_now_inner(&j.state).unwrap();
    let frozen = j.state.external.cancel("test");
    j.state.external.kick("test");
    assert_eq!(j.state.external.worker_state("test"), (false, false));
    drop(frozen);
    j.state.external.wait("test");
    assert_eq!(j.files().len(), 1);
}

#[test]
fn damaged_config_removes_no_orphans() {
    let j = Journal::external();
    let orphan = j.state.app_data_dir.join("user-backups").join("gone");
    std::fs::create_dir_all(&orphan).unwrap();
    let config = j.state.app_data_dir.join("config.json");
    let good = std::fs::read(&config).unwrap();
    std::fs::write(&config, "{ damaged").unwrap();
    j.state.external.start_up();
    assert!(orphan.is_dir());
    std::fs::write(&config, good).unwrap();
    j.state.external.start_up();
    assert!(!orphan.exists());
}

#[test]
fn the_next_start_copies_what_waits_while_the_journal_is_locked() {
    let j = Journal::external();
    create_backup_now_inner(&j.state).unwrap();
    assert!(lock_diary_inner(&j.state).unwrap());
    let next = ExternalBackups::new(j.state.app_data_dir.clone());
    next.start_up();
    next.wait("test");
    assert_eq!(pending_count(&j.store), 0);
    assert!(!j.files().is_empty());
}

/// An open that passed its unlocked check before the lock must not leave a decrypted snapshot.
#[test]
fn a_snapshot_installed_during_the_lock_is_closed() {
    let j = Journal::with_folder(false);
    let name = create_backup_now_inner(&j.state).unwrap().file_name;
    open_backup_readonly_inner(
        user(&name),
        Some(crate::db::fixture_password()),
        None,
        &j.state,
    )
    .unwrap();
    let ops = j.state.backup_ops.lock().unwrap();
    std::thread::scope(|scope| {
        let locking = scope.spawn(|| lock_diary_inner(&j.state).unwrap());
        let start = Instant::now();
        let late = loop {
            // The first close is over, and the lock now waits for `backup_ops`.
            if j.state.inspection.lock().unwrap().is_none() {
                break true;
            }
            if start.elapsed() > PATIENCE {
                break false;
            }
            std::thread::yield_now();
        };
        let dir = j.state.paths().unwrap().user_backups;
        let credential = backup::SnapshotCredential::Password(crate::db::fixture_password());
        let db = backup::open_snapshot_file(&dir, &name, credential).unwrap();
        *j.state.inspection.lock().unwrap() =
            Some(crate::commands::backup_inspect::InspectedSnapshot {
                journal_key: "test".into(),
                store: StoreKind::User,
                file_name: name.clone(),
                db,
                staged: None,
            });
        drop(ops);
        assert!(locking.join().unwrap() && late);
    });
    assert!(j.state.inspection.lock().unwrap().is_none());
}

// ── Triggers ──────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
enum Folder {
    Available,
    Offline,
    Held,
}

fn for_each_folder(trigger: SnapshotTrigger, run: impl Fn(&DiaryState) + Sync) {
    for folder in [Folder::Available, Folder::Offline, Folder::Held] {
        let j = Journal::external();
        if folder == Folder::Offline {
            j.go_offline();
        }
        let hold = if folder == Folder::Held {
            j.hold(LONG, None)
        } else {
            Hold::at(None)
        };
        promptly(&hold, || run(&j.state));

        let list = list_catalog(&j.store);
        assert_eq!(list.len(), 1, "{folder:?}");
        assert_eq!(list[0].meta.trigger, trigger);
        // The default folder gets nothing when the user selected another one.
        assert!(!j.state.paths().unwrap().user_backups.exists());
        if folder == Folder::Held {
            hold.wait_until_held();
            assert!(list[0].pending);
        }
        j.let_go(hold);
        j.state.external.wait("test");
        let expected = usize::from(folder == Folder::Offline);
        assert_eq!(pending_count(&j.store), expected, "{folder:?}");
        assert_eq!(j.drive().exists(), folder != Folder::Offline);
    }
}

#[test]
fn unlock_writes_locally_first() {
    for_each_folder(SnapshotTrigger::Unlock, snapshot_after_unlock);
}

#[test]
fn lock_and_exit_write_locally_first() {
    // The exit waits for this receiver, with a time budget.
    for_each_folder(SnapshotTrigger::Lock, |state| {
        take_connection_and_snapshot(state, SnapshotTrigger::Lock)
            .unwrap()
            .recv()
            .unwrap();
    });
}

#[test]
fn back_up_now_says_whether_the_backup_waits() {
    let j = Journal::external();
    assert!(!create_backup_and_copy(&j.state).unwrap().pending);
    let hold = j.hold(SHORT, Some(Step::Copy));
    let made = create_backup_and_copy(&j.state).unwrap();
    assert!(made.pending);
    let overview = backup_overview(&j.state).unwrap().user;
    let json = serde_json::to_value(&overview).unwrap();
    assert_eq!(json["external"]["status"], "unavailable");
    assert_eq!(json["external"]["copying"], false);
    j.let_go(hold);
    j.state.external.wait("test");
    assert_eq!(pending_count(&j.store), 0);
    j.go_offline();
    assert!(create_backup_and_copy(&j.state).unwrap().pending);
    assert_eq!(list_backups_inner(&j.state).unwrap().len(), 3);
}

// ── Reading the catalog ───────────────────────────────────────────────────────────────

#[test]
fn health_and_list_describe_the_selected_folder() {
    let journal = Journal::external();
    // A backup in the default folder must not be counted.
    let default = journal.state.paths().unwrap().user_backups;
    std::fs::create_dir_all(&default).unwrap();
    std::fs::write(default.join("backup-2024-01-01-00h00m00.db"), b"old").unwrap();

    let name = journal.copied();

    let health = get_backup_health_inner(&journal.state).unwrap();
    assert_eq!(health.snapshot_count, 1);
    let list = list_backups_inner(&journal.state).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].meta.file_name, name);

    let journal = Journal::with_folder(false);
    assert_eq!(
        get_backup_health_inner(&journal.state)
            .unwrap()
            .snapshot_count,
        0
    );
    create_backup_and_copy(&journal.state).unwrap();
    assert_eq!(
        get_backup_health_inner(&journal.state)
            .unwrap()
            .snapshot_count,
        1
    );
}

#[test]
fn places_name_the_folder_of_each_group_of_backups() {
    let j = Journal::external();
    let app = j.state.app_data_dir.clone();
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    j.copied();
    let places = backup_places("test", &j.state).unwrap();
    assert_eq!(places.selected.as_deref(), j.drive().to_str());
    assert_eq!(places.user, Some(text(&j.store.dir())));
    assert_eq!((places.safety, places.waiting), (None, None));

    let safety = j.state.paths().unwrap().safety_backups;
    std::fs::create_dir_all(&safety).unwrap();
    std::fs::write(safety.join("backup-2026-01-01-00h00m00.db"), "x").unwrap();
    j.go_offline();
    create_backup_and_copy(&j.state).unwrap();
    lock_diary_inner(&j.state).unwrap();
    j.state.external.wait("test");
    let places = backup_places("test", &j.state).unwrap();
    assert_eq!(places.safety, Some(text(&safety)));
    let waiting = places.waiting.unwrap();
    assert_eq!(waiting.count, pending_count(&j.store));
    // The user can go to the shown folder and find that number of files.
    assert_eq!(
        backup::list_snapshots(Path::new(&waiting.path))
            .unwrap()
            .len(),
        waiting.count
    );

    let other = backup_places("other", &j.state).unwrap();
    let journals = load_journals(&app);
    let (_, default) = crate::config::registered_paths(&journals[1]).unwrap();
    assert_eq!((other.selected, other.user), (None, Some(text(&default))));
    assert!(backup_places("unknown", &j.state).is_err());
}

#[test]
fn the_locked_overview_of_a_selected_folder_carries_no_path() {
    for folder in [Folder::Available, Folder::Offline, Folder::Held] {
        let j = Journal::external();
        j.copied();
        lock_diary_inner(&j.state).unwrap();
        if folder == Folder::Offline {
            j.go_offline();
            j.state.external.kick("test");
            j.state.external.wait("test");
        }
        let hold = if folder == Folder::Held {
            j.hold(LONG, None)
        } else {
            Hold::at(None)
        };
        if folder == Folder::Held {
            j.state.external.kick("test");
            hold.wait_until_held();
        }
        let json = promptly(&hold, || {
            serde_json::to_string(&backup_overview(&j.state).unwrap()).unwrap()
        });
        assert!(json.contains("last_copy_at") && json.contains("backup-"));
        for secret in ["drive", "unplugged", "Private name", "First", "body"] {
            assert!(!json.contains(secret), "leaked {secret}");
        }
        assert_eq!(json.contains("\"unavailable\""), folder == Folder::Offline);
        j.let_go(hold);
    }
}

// ── Commands that read or change files ────────────────────────────────────────────────

#[test]
fn every_command_works_on_a_copy_of_the_backup() {
    let j = Journal::external();
    let name = j.copied();
    let original = std::fs::read(j.store.dir().join(&name)).unwrap();
    assert!(verify_backup_inner(user(&name), &j.state).unwrap().verified);
    let report = check_backup_credentials_inner(user(&name), &j.state).unwrap();
    assert!(!report.differs_from_live);
    open_backup_readonly_inner(
        user(&name),
        Some(crate::db::fixture_password()),
        None,
        &j.state,
    )
    .unwrap();
    assert!(j.state.inspection.lock().unwrap().is_some());
    j.write("Second");
    assert!(
        restore_backup_inner(user(&name), &j.state)
            .unwrap()
            .restored
    );
    assert_eq!(j.titles(), ["First"]);
    assert!(j.state.inspection.lock().unwrap().is_none());
    let mut dir = std::fs::read_dir(j.state.app_data_dir.join("staging")).unwrap();
    assert!(dir.next().is_none(), "a local copy stays");
    // Neither SQLite nor a command changed the store.
    assert_eq!(std::fs::read(j.store.dir().join(&name)).unwrap(), original);
    assert_eq!(std::fs::read_dir(j.store.dir()).unwrap().count(), 2);

    delete_backup_inner(user(&name), &j.state).unwrap();
    assert!(j.files().is_empty() && list_catalog(&j.store).is_empty());
}

#[test]
fn a_locked_journal_refuses_every_command_on_a_file() {
    let j = Journal::external();
    let name = j.copied();
    lock_diary_inner(&j.state).unwrap();
    // Any contact with the folder would block.
    let hold = j.hold(LONG, None);
    promptly(&hold, || {
        let locked = "Journal must be unlocked";
        let s = &j.state;
        assert_eq!(verify_backup_inner(user(&name), s).unwrap_err(), locked);
        assert_eq!(delete_backup_inner(user(&name), s).unwrap_err(), locked);
        assert_eq!(restore_backup_inner(user(&name), s).unwrap_err(), locked);
        let open =
            open_backup_readonly_inner(user(&name), Some(crate::db::fixture_password()), None, s);
        assert_eq!(open.unwrap_err(), locked);
        assert_eq!(delete_user_backups_inner("test", s).unwrap_err(), locked);
        let change = set_user_backups_folder_inner("test", None, true, false, s);
        assert_eq!(change.unwrap_err(), locked);
    });
    j.let_go(hold);
}

/// Runs `command` against a folder that does not answer.
fn expect_no_answer(command: impl Fn(&Journal, &str) -> Result<(), String> + Sync) {
    let j = Journal::external();
    let name = j.copied();
    let hold = j.hold(SHORT, None);
    let result = promptly(&hold, || {
        std::thread::scope(|scope| {
            let running = scope.spawn(|| command(&j, &name));
            hold.wait_until_held();
            assert!(j.state.backup_ops.try_lock().is_ok());
            assert!(j.state.db.try_lock().is_ok());
            running.join().unwrap()
        })
    });
    assert_eq!(result.unwrap_err(), ERR_NO_ANSWER);
    j.let_go(hold);
    // The thread that came back changed nothing.
    assert_eq!(j.files(), [name.as_str()]);
    assert_eq!(list_catalog(&j.store).len(), 1);
    assert!(j.state.inspection.lock().unwrap().is_none());
    assert_eq!((j.titles(), j.safety_copies()), (vec!["First".into()], 0));
    // The journal can use the folder again.
    assert!(verify_backup_inner(user(&name), &j.state).is_ok());
}

#[test]
fn verify_after_time_limit_changes_nothing() {
    expect_no_answer(|j, name| verify_backup_inner(user(name), &j.state).map(|_| ()));
}

#[test]
fn credential_check_after_time_limit_changes_nothing() {
    expect_no_answer(|j, name| check_backup_credentials_inner(user(name), &j.state).map(|_| ()));
}

#[test]
fn restore_after_time_limit_changes_nothing() {
    expect_no_answer(|j, name| restore_backup_inner(user(name), &j.state).map(|_| ()));
}

#[test]
fn inspection_after_time_limit_installs_nothing() {
    expect_no_answer(|j, name| {
        open_backup_readonly_inner(
            user(name),
            Some(crate::db::fixture_password()),
            None,
            &j.state,
        )
        .map(|_| ())
    });
}

#[test]
fn delete_after_time_limit_changes_nothing() {
    expect_no_answer(|j, name| delete_backup_inner(user(name), &j.state));
}

#[test]
fn delete_all_after_time_limit_changes_nothing() {
    expect_no_answer(|j, _| {
        crate::config::set_user_backups_enabled(&j.state.app_data_dir, "test", false).unwrap();
        delete_user_backups_inner("test", &j.state).map(|_| ())
    });
}

#[test]
fn reveal_after_time_limit_opens_nothing() {
    expect_no_answer(|j, _| {
        reveal_store(StoreKind::User, "test", &j.state, |_| {
            panic!("opened a folder that did not answer")
        })
    });
}

#[test]
fn reveal_selects_the_newest_copied_backup() {
    let j = Journal::external();
    let name = j.copied();
    let (tx, rx) = mpsc::channel();
    let show = |tx: mpsc::Sender<PathBuf>| {
        move |target: &Path| {
            tx.send(target.to_owned()).unwrap();
            Ok(())
        }
    };
    reveal_store(StoreKind::User, "test", &j.state, show(tx.clone())).unwrap();
    assert_eq!(rx.recv().unwrap(), j.store.dir().join(name));
    j.go_offline();
    let error = reveal_store(StoreKind::User, "test", &j.state, show(tx)).unwrap_err();
    assert_eq!(error, CopyStatus::Unavailable.message());
}

#[test]
fn restore_after_journal_switch_is_refused() {
    let relock = |j: &Journal| {
        lock_diary_inner(&j.state).unwrap();
        j.reopen();
    };
    let switch = |j: &Journal| {
        lock_diary_inner(&j.state).unwrap();
        switch_journal_inner("other".into(), &j.state).unwrap();
        let db = j.state.paths().unwrap().db_path;
        *j.state.db.lock().unwrap() = Some(test_password_journal(&db));
    };
    let interrupts: [&(dyn Fn(&Journal) + Sync); 2] = [&relock, &switch];
    for interrupt in interrupts {
        let j = Journal::external();
        let name = j.copied();
        let hold = j.hold(LONG, Some(Step::Copy));
        std::thread::scope(|scope| {
            let restore = scope.spawn(|| restore_backup_inner(user(&name), &j.state));
            hold.wait_until_held();
            interrupt(&j);
            let before = j.titles();
            hold.release();
            assert_eq!(
                restore.join().unwrap().unwrap_err(),
                "Journal selection changed"
            );
            assert_eq!((j.titles(), j.safety_copies()), (before, 0));
        });
        j.let_go(hold);
    }
}

#[test]
fn second_operation_fails_fast() {
    let j = Journal::external();
    let name = j.copied();
    let hold = j.hold(LONG, None);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| verify_backup_inner(user(&name), &j.state));
        hold.wait_until_held();
        promptly(&hold, || {
            let second = delete_backup_inner(user(&name), &j.state);
            assert_eq!(second.unwrap_err(), ERR_BUSY);
            assert_eq!(j.change(None, false).unwrap_err(), ERR_BUSY);
        });
        hold.release();
        first.join().unwrap().unwrap();
    });
    delete_backup_inner(user(&name), &j.state).unwrap();
}

#[test]
fn delete_all_clears_the_queue_and_reports_what_stays() {
    let j = Journal::external();
    j.copied();
    j.go_offline();
    assert!(create_backup_and_copy(&j.state).unwrap().pending);
    assert!(
        delete_user_backups_inner("test", &j.state).is_err(),
        "automatic backups are on"
    );
    crate::config::set_user_backups_enabled(&j.state.app_data_dir, "test", false).unwrap();
    let summary = delete_user_backups_inner("test", &j.state).unwrap();
    assert!(summary.folder_unavailable);
    assert_eq!((summary.deleted, summary.failed), (1, 1));
    assert_eq!(pending_count(&j.store), 0);
}

// ── Change of the folder ──────────────────────────────────────────────────────────────

#[test]
fn the_folder_changes_there_and_back() {
    let j = Journal::with_folder(false);
    let name = create_backup_now_inner(&j.state).unwrap().file_name;
    let default = j.state.paths().unwrap().user_backups;

    let changed = j.change(Some(j.drive()), true).unwrap();
    assert!(changed.changed);
    assert_eq!((changed.report.moved, changed.report.left), (1, 0));
    assert!(!changed.warnings.contains(&FolderWarning::LocalOnly));
    assert_eq!(j.files(), [name.as_str()]);
    assert!(snapshots_in(&default).is_empty());
    assert_eq!(j.state.paths().unwrap().external, Some(j.store.clone()));
    j.copied();

    let changed = j.change(None, true).unwrap();
    assert_eq!(changed.report.moved, 2);
    assert_eq!(j.state.paths().unwrap().external, None);
    let default = j.state.paths().unwrap().user_backups;
    assert_eq!(snapshots_in(&default).len(), 2);
    assert!(j.files().is_empty() && !j.store.local_dir().exists());
    assert_eq!(list_backups_inner(&j.state).unwrap().len(), 2);
}

#[test]
fn a_change_without_a_move_leaves_the_backups() {
    let j = Journal::with_folder(false);
    create_backup_now_inner(&j.state).unwrap();
    let default = j.state.paths().unwrap().user_backups;
    let changed = j.change(Some(j.drive()), false).unwrap();
    assert_eq!(changed.report.moved, 0);
    assert_eq!(snapshots_in(&default).len(), 1);
    assert!(list_backups_inner(&j.state).unwrap().is_empty());
}

#[test]
fn a_change_away_from_an_offline_folder_keeps_the_queue() {
    let j = Journal::external();
    j.copied();
    j.go_offline();
    let waiting = create_backup_and_copy(&j.state).unwrap();
    assert!(waiting.pending);
    let changed = j.change(None, true).unwrap();
    assert!(changed.report.old_unavailable);
    let default = j.state.paths().unwrap().user_backups;
    assert_eq!(snapshots_in(&default), [waiting.snapshot.file_name]);
}

#[test]
fn a_change_away_from_a_held_folder_is_possible() {
    let j = Journal::external();
    let name = j.copied();
    let hold = j.hold(SHORT, None);
    assert_eq!(
        verify_backup_inner(user(&name), &j.state).unwrap_err(),
        ERR_NO_ANSWER
    );
    // The first thread still blocks. Only the old folder is held, and the change to the
    // default one asks it once.
    let hold_check = Hold::at(Some(Step::Check));
    j.state
        .external
        .set_test_io(SHORT, Some(Arc::clone(&hold_check) as _));
    let changed = promptly(&hold_check, || j.change(None, true)).unwrap();
    assert!(changed.report.old_unavailable);
    assert_eq!(j.state.paths().unwrap().external, None);
    j.let_go(hold);
    j.let_go(hold_check);
    assert_eq!(j.files(), [name]);
}

#[test]
fn a_failed_change_leaves_the_old_folder_in_use() {
    let j = Journal::with_folder(false);
    let name = create_backup_now_inner(&j.state).unwrap().file_name;
    let default = j.state.paths().unwrap().user_backups;
    let hold = j.hold(LONG, Some(Step::Manifest));
    std::thread::scope(|scope| {
        let change = scope.spawn(|| j.change(Some(j.drive()), true));
        hold.wait_until_held();
        // A lock during the copy ends the session that asked for the change.
        lock_diary_inner(&j.state).unwrap();
        hold.release();
        assert!(change.join().unwrap().is_err());
    });
    j.let_go(hold);
    assert_eq!(j.state.paths().unwrap().external, None);
    let journals = load_journals(&j.state.app_data_dir);
    assert!(journals.iter().all(|c| c.user_backups_dir.is_none()));
    assert!(snapshots_in(&default).contains(&name));
    assert!(!j.store.dir().exists(), "the new store stays");
}

#[test]
fn a_backup_made_during_the_change_moves_as_well() {
    let j = Journal::with_folder(false);
    create_backup_now_inner(&j.state).unwrap();
    let hold = j.hold(LONG, Some(Step::Flush));
    std::thread::scope(|scope| {
        let change = scope.spawn(|| j.change(Some(j.drive()), true));
        hold.wait_until_held();
        create_backup_now_inner(&j.state).unwrap();
        hold.release();
        assert_eq!(change.join().unwrap().unwrap().report.moved, 2);
    });
    j.let_go(hold);
    assert_eq!(j.files().len(), 2);
}

#[test]
fn the_same_folder_again_repairs_the_store() {
    let j = Journal::external();
    let name = j.copied();
    std::fs::write(j.store.dir().join("manifest.json"), "damaged").unwrap();
    let repair =
        |rebuild| set_user_backups_folder_inner("test", Some(j.drive()), true, rebuild, &j.state);
    assert_eq!(
        repair(false).unwrap_err(),
        crate::backup::external::ERR_STORE_NEEDS_REPAIR
    );
    assert!(!repair(true).unwrap().changed);
    j.state.external.wait("test");
    assert_eq!(j.files(), [name]);
    let status = catalog_overview(&j.store).status;
    assert_eq!(status, Some(CopyStatus::Published));
}

#[test]
fn a_journal_move_leaves_the_store_where_it_is() {
    let j = Journal::external();
    let name = j.copied();
    let new = j.fixture.path().join("moved");
    std::fs::create_dir(&new).unwrap();
    crate::commands::auth::change_diary_directory_with_auto_lock_inner(
        new.to_str().unwrap(),
        &j.state,
        true,
    )
    .unwrap();
    let paths = j.state.paths().unwrap();
    assert_eq!(paths.db_path, new.join("diary.db"));
    assert_eq!(paths.external, Some(j.store.clone()));
    assert!(j.files().contains(&name));
    let saved = &load_journals(&j.state.app_data_dir)[0];
    assert_eq!(saved.user_backups_dir.as_deref(), j.drive().to_str());
}

#[test]
fn removal_of_a_journal_keeps_the_files_in_the_folder() {
    let j = Journal::external();
    let name = j.copied();
    lock_diary_inner(&j.state).unwrap();
    // The folder does not answer: the removal must not need it.
    let hold = j.hold(LONG, None);
    j.state.external.kick("test");
    hold.wait_until_held();
    promptly(&hold, || {
        remove_registration("test", false, 0, &j.state, || Ok(())).unwrap()
    });
    assert!(!j.store.local_dir().exists());
    j.let_go(hold);
    assert!(!j.store.local_dir().exists(), "a late copy wrote it again");
    assert_eq!(j.files(), [name]);
}

#[test]
fn a_lock_snapshot_after_the_removal_writes_nothing() {
    for config_damaged in [false, true] {
        let j = Journal::external();
        let paths = j.state.paths().unwrap();
        // The lock takes the connection, and its thread starts only after the removal.
        let db = j.state.db.lock().unwrap().take().unwrap();
        remove_registration("test", false, 0, &j.state, || Ok(())).unwrap();
        if config_damaged {
            std::fs::write(j.state.app_data_dir.join("config.json"), "damaged").unwrap();
        }
        snapshot_detached(
            db,
            paths.user_target(&j.state.app_data_dir),
            SnapshotTrigger::Lock,
            Arc::clone(&j.state.backup_ops),
            j.state.external.clone(),
        )
        .recv_timeout(PATIENCE)
        .unwrap();
        // A damaged configuration does not prove a removal, so the backup is made.
        assert_eq!(pending_count(&j.store) > 0, config_damaged);
        assert_eq!(j.store.local_dir().exists(), config_damaged);
    }
}

#[test]
fn removal_deletes_waiting_backups_only_after_consent() {
    for setting_lost in [false, true] {
        let j = Journal::external();
        j.go_offline();
        create_backup_and_copy(&j.state).unwrap();
        lock_diary_inner(&j.state).unwrap();
        j.state.external.wait("test");
        let app = &j.state.app_data_dir;
        if setting_lost {
            // An older app version drops the setting. The backups still wait.
            let mut journals = load_journals(app);
            journals[0].user_backups_dir = None;
            save_journals(app, &journals, "test").unwrap();
        }
        let waiting = count_waiting_backups_inner("test", &j.state).unwrap();
        assert!(waiting > 0);
        assert_eq!(
            remove_registration("test", true, waiting - 1, &j.state, || Ok(())).unwrap_err(),
            "Backups that wait on this device were not confirmed"
        );
        assert_eq!(pending_count(&j.store), waiting);
        assert!(load_journals(app)
            .iter()
            .any(|journal| journal.id == "test"));

        remove_registration("test", false, waiting, &j.state, || Ok(())).unwrap();
        assert!(!j.store.local_dir().exists());
        assert!(load_journals(app)
            .iter()
            .all(|journal| journal.id != "test"));
    }
}

#[test]
fn removal_is_refused_when_the_waiting_backups_cannot_be_counted() {
    let j = Journal::external();
    // A real lock takes a backup on its own thread, which can make the outbox at any time.
    *j.state.db.lock().unwrap() = None;
    std::fs::create_dir_all(j.store.local_dir()).unwrap();
    std::fs::write(j.store.local_dir().join("outbox"), "not a folder").unwrap();
    assert!(count_waiting_backups_inner("test", &j.state).is_err());
    assert!(remove_registration("test", false, 99, &j.state, || Ok(())).is_err());
    assert!(j.store.local_dir().exists());
}

#[test]
fn an_offline_store_is_no_target_for_a_journal_or_a_file() {
    let j = Journal::external();
    j.go_offline();
    let app = &j.state.app_data_dir;
    for dir in [j.store.dir(), j.store.local_dir().to_owned()] {
        assert_eq!(
            validate_destination(app, dir.to_str().unwrap(), Some("new.db")).unwrap_err(),
            "Path is a backup snapshot"
        );
        let file = dir.join("photo.png");
        assert!(crate::commands::destination::ensure_safe_destination(&file, &j.state).is_err());
    }
    let beside = j.fixture.path().join("photo.png");
    crate::commands::destination::ensure_safe_destination(&beside, &j.state).unwrap();
}

// ── Recovery of a journal from a file ─────────────────────────────────────────────────

struct Recovery {
    journal: Journal,
    source: PathBuf,
    folder: PathBuf,
}

impl Recovery {
    fn new(prepare: impl FnOnce(&crate::db::DatabaseConnection)) -> Self {
        let journal = Journal::with_folder(false);
        let source = journal.fixture.path().join("backup-2024-05-01-10h00m00.db");
        let db = test_password_journal(&source);
        prepare(&db);
        drop(db);
        let folder = journal.fixture.path().join("recovered");
        std::fs::create_dir(&folder).unwrap();
        Self {
            journal,
            source,
            folder,
        }
    }

    fn finish(&self, token: &str, file: &str) -> Result<crate::config::JournalInfo, String> {
        let state = &self.journal.state;
        let folder = self.folder.to_str().unwrap().to_owned();
        finish_inner(token, "Back".into(), folder, file.into(), state, || {
            lock_diary_inner(state).map(|_| ())
        })
    }

    fn staged(&self) -> usize {
        let staging = self.journal.state.app_data_dir.join("staging");
        std::fs::read_dir(staging).map_or(0, |d| d.count())
    }
}

#[test]
fn a_recovered_journal_is_selected_and_locked() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    let before = std::fs::read(&r.source).unwrap();
    let offer = prepare_inner(r.source.clone(), state).unwrap();
    let json = serde_json::to_string(&offer).unwrap();
    assert!(!json.contains("staging") && !json.contains("backup-2024"));
    assert!(
        !r.journal.titles().is_empty(),
        "the open journal stays open"
    );

    let info = r.finish(&offer.token, "back.db").unwrap();
    assert!(state.db.lock().unwrap().is_none());
    let paths = state.paths().unwrap();
    assert_eq!(paths.journal_id, Some(info.id));
    assert_eq!(paths.db_path, r.folder.join("back.db"));
    assert_eq!(r.staged(), 0);
    perform_unlock(UnlockMode::Password(crate::db::fixture_password()), state).unwrap();
    assert_eq!(std::fs::read(&r.source).unwrap(), before);
}

#[test]
fn a_bad_or_cancelled_token_recovers_nothing() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    let first = prepare_inner(r.source.clone(), state).unwrap().token;
    let second = prepare_inner(r.source.clone(), state).unwrap().token;
    assert_eq!(r.staged(), 1, "a new preparation replaces the old one");
    assert!(r.finish(&first, "back.db").is_err());
    cancel_inner(&first, state).unwrap();
    assert_eq!(r.staged(), 1, "an old token cancels nothing");
    cancel_inner(&second, state).unwrap();
    assert_eq!(r.staged(), 0);
    assert!(r.finish(&second, "back.db").is_err());
    assert_eq!(std::fs::read_dir(&r.folder).unwrap().count(), 0);
    assert_eq!(load_journals(&state.app_data_dir).len(), 2);
    assert!(
        state.db.lock().unwrap().is_some(),
        "a refusal locks nothing"
    );
}

#[test]
fn a_failed_registration_removes_the_new_file() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    let token = prepare_inner(r.source.clone(), state).unwrap().token;
    let config = state.app_data_dir.join("config.json");
    let good = std::fs::read(&config).unwrap();
    std::fs::write(&config, "{ damaged").unwrap();
    assert!(r.finish(&token, "back.db").is_err());
    assert_eq!(std::fs::read_dir(&r.folder).unwrap().count(), 0);
    // The checked copy is still there, so the user can try again.
    std::fs::write(&config, good).unwrap();
    r.finish(&token, "back.db").unwrap();
}

#[test]
fn recovery_never_replaces_a_file_and_refuses_a_backup_folder() {
    let mut r = Recovery::new(|_| {});
    let token = prepare_inner(r.source.clone(), &r.journal.state)
        .unwrap()
        .token;
    std::fs::write(r.folder.join("mine.db"), "mine").unwrap();
    assert!(r.finish(&token, "mine.db").is_err());
    assert_eq!(std::fs::read(r.folder.join("mine.db")).unwrap(), b"mine");
    r.folder = r.folder.join("backups");
    std::fs::create_dir(&r.folder).unwrap();
    assert_eq!(
        r.finish(&token, "back.db").unwrap_err(),
        "Path is a backup snapshot"
    );
    assert!(prepare_inner("relative.db".into(), &r.journal.state).is_err());
}

#[test]
fn the_all_methods_rule_applies_to_a_recovered_journal() {
    let r = Recovery::new(|db| set_db_setting(db, "require_all_auth", "true").unwrap());
    let state = &r.journal.state;
    let offer = prepare_inner(r.source.clone(), state).unwrap();
    assert!(offer.info.require_all_auth);
    r.finish(&offer.token, "back.db").unwrap();
    let error =
        perform_unlock(UnlockMode::Password(crate::db::fixture_password()), state).unwrap_err();
    assert!(state.db.lock().unwrap().is_none(), "{error}");
}

#[test]
fn a_recovered_local_journal_gets_the_device_key_without_showing_it() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    std::fs::remove_file(&r.source).unwrap();
    drop(crate::db::create_database_auto(&r.source, &[7; 32]).unwrap());
    let key = hex::encode([7u8; 32]);
    let mut journals = load_journals(&state.app_data_dir);
    journals[1].auto_key = Some(key.clone());
    save_journals(&state.app_data_dir, &journals, "test").unwrap();

    let offer = prepare_inner(r.source.clone(), state).unwrap();
    assert!(!serde_json::to_string(&offer).unwrap().contains(&key));
    let info = r.finish(&offer.token, "back.db").unwrap();
    assert!(info.auto_protected);
    assert!(!serde_json::to_string(&info).unwrap().contains(&key));
    let saved = load_journals(&state.app_data_dir);
    assert_eq!(saved.last().unwrap().auto_key, Some(key));
}

#[test]
fn a_backup_file_on_a_drive_that_does_not_answer_stops() {
    let r = Recovery::new(|_| {});
    let hold = r.journal.hold(SHORT, None);
    let result = promptly(&hold, || prepare_inner(r.source.clone(), &r.journal.state));
    assert_eq!(result.unwrap_err(), ERR_NO_ANSWER);
    r.journal.let_go(hold);
    assert!(r.journal.state.recovery.lock().unwrap().is_none());
    assert_eq!(r.staged(), 0);
}

#[test]
fn a_recovery_cancels_the_job_that_holds_the_open_journal() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    let token = prepare_inner(r.source.clone(), state).unwrap().token;
    crate::commands::jobs::tests::assert_cancels_job(state, |_| r.finish(&token, "back.db"))
        .unwrap();
    assert!(state.db.lock().unwrap().is_none());
}

#[test]
fn an_error_after_the_registration_is_not_a_failed_recovery() {
    let r = Recovery::new(|_| {});
    let state = &r.journal.state;
    let token = prepare_inner(r.source.clone(), state).unwrap().token;
    let locks = AtomicUsize::new(0);
    let folder = r.folder.to_str().unwrap().to_owned();
    let info = finish_inner(
        &token,
        "Back".into(),
        folder,
        "back.db".into(),
        state,
        || match locks.fetch_add(1, Ordering::SeqCst) {
            0 => Ok(()),
            _ => Err("Journal state lock failed".into()),
        },
    )
    .unwrap();
    let saved = load_journals(&state.app_data_dir);
    assert!(saved.iter().any(|j| j.id == info.id));
    assert!(r.folder.join("back.db").is_file());
}

#[test]
fn a_refused_change_lets_the_copy_continue() {
    let j = Journal::external();
    create_backup_now_inner(&j.state).unwrap();
    let hold = j.hold(LONG, Some(Step::Copy));
    j.state.external.kick("test");
    hold.wait_until_held();
    let missing = j.fixture.path().join("no-such-folder");
    assert!(j.change(Some(&missing), true).is_err());
    j.let_go(hold);
    j.state.external.wait("test");
    assert_eq!((j.files().len(), pending_count(&j.store)), (1, 0));
}
