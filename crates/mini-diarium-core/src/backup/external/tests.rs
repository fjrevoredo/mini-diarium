use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use super::catalog::{self, CatalogGuard, ExternalManifest, ManifestState, MAX_PENDING_MANUAL};
use super::publish::reconcile;
use super::setup::*;
use super::*;
use crate::backup::{
    create_snapshot, list_snapshots, restore_from_snapshot, BackupContext, SafetyBackupsDir,
    SkipReason, SnapshotMeta, SnapshotOutcome, SnapshotTrigger, UserBackupsDir, MANIFEST_FILE,
};
use crate::config::{save_journals, set_user_backups_dir, JournalConfig};
use crate::db::{create_database, insert_entry, DatabaseConnection, DiaryEntry};

const ID: &str = "0123456789abcdef";

// ── Fixture ───────────────────────────────────────────────────────────────────────────

struct Fixture {
    tmp: tempfile::TempDir,
    app: PathBuf,
    chosen: PathBuf,
    db_path: PathBuf,
    db: Option<DatabaseConnection>,
    store: ExternalStore,
}

impl Fixture {
    /// A journal with a prepared store in `chosen`.
    fn new() -> Self {
        let f = Self::without_store();
        prepare_store(&f.store, false, &RealIo).unwrap();
        f
    }

    fn without_store() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("app");
        let chosen = tmp.path().join("chosen");
        let journal = tmp.path().join("journal");
        for dir in [&app, &chosen, &journal] {
            fs::create_dir(dir).unwrap();
        }
        let db_path = journal.join("diary.db");
        let db = create_database(&db_path, "pw".into()).unwrap();
        let store = ExternalStore::new(&app, ID, &chosen).unwrap();
        let f = Self {
            tmp,
            app,
            chosen,
            db_path,
            db: Some(db),
            store,
        };
        f.edit("first");
        f
    }

    fn db(&self) -> &DatabaseConnection {
        self.db.as_ref().unwrap()
    }

    fn edit(&self, title: &str) {
        insert_entry(self.db(), &entry(title)).unwrap();
    }

    fn stage(&self, trigger: SnapshotTrigger) -> SnapshotOutcome {
        stage_snapshot(self.db(), &self.store, &self.db_path, Some("1.0"), trigger).unwrap()
    }

    fn stage_manual(&self) -> String {
        name_of(&self.stage(SnapshotTrigger::Manual))
    }

    fn publish(&self) -> CopyStatus {
        publish_pending(&self.store, &self.db_path, true, &RealIo)
    }

    fn published(&self) -> String {
        let name = self.stage_manual();
        assert_eq!(self.publish(), CopyStatus::Published);
        name
    }

    fn journal(&self) -> JournalConfig {
        journal(ID, self.db_path.parent().unwrap())
    }

    fn default_dir(&self) -> PathBuf {
        self.db_path.parent().unwrap().join("backups").join("diary")
    }

    fn default_snapshot(&self) -> String {
        let dir = UserBackupsDir(self.default_dir());
        let ctx = BackupContext::user(&self.db_path, &dir, None, true);
        name_of(&create_snapshot(self.db(), &ctx, SnapshotTrigger::Manual).unwrap())
    }

    fn manifest(&self) -> ExternalManifest {
        match catalog::read_manifest(&self.store.dir()).unwrap() {
            ManifestState::Readable(m) => m,
            _ => panic!("no manifest"),
        }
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

fn journal(id: &str, dir: &Path) -> JournalConfig {
    JournalConfig {
        id: id.into(),
        name: "Test".into(),
        path: dir.to_str().unwrap().into(),
        db_filename: Some("diary.db".into()),
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        require_all_auth: None,
        auto_key: None,
    }
}

fn name_of(outcome: &SnapshotOutcome) -> String {
    outcome.created().expect("no snapshot").file_name.clone()
}

/// The snapshots in a folder.
fn files(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("backup-"))
        .collect()
}

fn temps(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .filter(|e| super::io::is_owned_temp(e.as_ref().unwrap().file_name().to_str().unwrap()))
        .count()
}

fn set_of(names: &[&String]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Runs a closure at each step.
struct Hook<F>(F);
impl<F: Fn(Step) -> io::Result<()> + Send + Sync> StoreIo for Hook<F> {
    fn before(&self, step: Step) -> io::Result<()> {
        (self.0)(step)
    }
}

fn fail_at(at: Step) -> impl StoreIo {
    Hook(move |step| {
        if step == at {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(())
        }
    })
}

struct Cancelled;
impl StoreIo for Cancelled {
    fn before(&self, _: Step) -> io::Result<()> {
        Ok(())
    }
    fn cancelled(&self) -> bool {
        true
    }
}

fn set_age(path: &Path, age: Duration) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
}

#[cfg(windows)]
fn link_dir(link: &Path, target: &Path) {
    // A junction needs no privilege, unlike a symbolic link.
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(unix)]
fn link_dir(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn unlink_dir(link: &Path) {
    fs::remove_dir(link).unwrap();
}

#[cfg(unix)]
fn unlink_dir(link: &Path) {
    fs::remove_file(link).unwrap();
}

// ── Rename without hard links ─────────────────────────────────────────────────────────

#[test]
#[cfg(not(windows))]
fn reserve_and_rename_moves_the_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from"), tmp.path().join("to"));
    fs::write(&from, b"new").unwrap();
    super::io::reserve_and_rename(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"new");
    assert!(!from.exists());
}

#[test]
#[cfg(not(windows))]
fn reserve_and_rename_keeps_an_existing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from"), tmp.path().join("to"));
    fs::write(&from, b"new").unwrap();
    fs::write(&to, b"old").unwrap();
    let error = super::io::reserve_and_rename(&from, &to).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&to).unwrap(), b"old");
    assert_eq!(fs::read(&from).unwrap(), b"new");
}

#[test]
#[cfg(not(windows))]
fn reserve_and_rename_removes_the_reservation_when_the_rename_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let (missing, to) = (tmp.path().join("missing"), tmp.path().join("to"));
    let error = super::io::reserve_and_rename(&missing, &to).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(!to.exists());
}

// ── Store identity and location guards ────────────────────────────────────────────────

#[test]
fn store_refuses_an_unsafe_id_and_a_relative_path() {
    let abs = std::env::temp_dir();
    for id in ["", "..", "A", "a/b", "con"] {
        assert!(ExternalStore::new(&abs, id, &abs).is_err(), "{id}");
    }
    assert!(ExternalStore::new(&abs, ID, Path::new("relative")).is_err());
}

#[test]
fn external_location_covers_store_catalog_and_staging() {
    let f = Fixture::new();
    save_journals(&f.app, &[f.journal()], ID).unwrap();
    set_user_backups_dir(&f.app, ID, Some(&f.chosen)).unwrap();
    // The guard must work without the folder.
    fs::remove_dir_all(&f.chosen).unwrap();
    for path in [
        f.store.dir().join("x.db"),
        f.app.join("user-backups"),
        f.app.join("staging").join("x"),
    ] {
        assert!(is_external_location(&f.app, &path), "{path:?}");
    }
    #[cfg(windows)]
    assert!(is_external_location(
        &f.app,
        Path::new(&f.store.dir().to_str().unwrap().to_uppercase())
    ));
    assert!(!is_external_location(&f.app, &f.chosen.join("other.db")));
    assert!(!is_external_location(&f.app, &f.db_path));
}

// ── Setup ─────────────────────────────────────────────────────────────────────────────

fn refuse(f: &Fixture, chosen: &Path) -> String {
    validate_folder(&f.app, &[f.journal()], ID, chosen).unwrap_err()
}

#[test]
fn folder_must_be_an_existing_absolute_directory() {
    let f = Fixture::without_store();
    assert_eq!(refuse(&f, Path::new("relative")), ERR_NOT_ABSOLUTE);
    assert_eq!(refuse(&f, &f.tmp.path().join("missing")), ERR_NOT_A_FOLDER);
    assert_eq!(refuse(&f, &f.db_path), ERR_NOT_A_FOLDER);
    let warnings = validate_folder(&f.app, &[f.journal()], ID, &f.chosen).unwrap();
    assert!(!warnings.contains(&FolderWarning::LocalOnly));
}

#[test]
fn folder_in_app_data_or_safety_store_is_refused() {
    let f = Fixture::without_store();
    let safety = f.app.join("safety").join(ID);
    fs::create_dir_all(&safety).unwrap();
    assert_eq!(refuse(&f, &f.app), ERR_RESERVED_FOLDER);
    assert_eq!(refuse(&f, &safety), ERR_RESERVED_FOLDER);
}

#[test]
fn folder_in_a_default_store_is_refused() {
    let f = Fixture::without_store();
    fs::create_dir_all(f.default_dir()).unwrap();
    assert_eq!(refuse(&f, &f.default_dir()), ERR_RESERVED_FOLDER);
    assert_eq!(
        refuse(&f, f.default_dir().parent().unwrap()),
        ERR_RESERVED_FOLDER
    );
}

#[test]
fn folder_in_an_external_store_of_any_journal_is_refused() {
    let f = Fixture::without_store();
    let inside = f.chosen.join("fenmark-other1").join("deep");
    fs::create_dir_all(&inside).unwrap();
    let journals = [f.journal(), journal("other1", f.tmp.path())];
    assert_eq!(
        validate_folder(&f.app, &journals, ID, &inside).unwrap_err(),
        ERR_RESERVED_FOLDER
    );
}

#[test]
#[cfg(windows)]
fn junction_to_app_data_is_refused() {
    let f = Fixture::without_store();
    let link = f.tmp.path().join("link");
    link_dir(&link, &f.app);
    assert_eq!(refuse(&f, &link), ERR_RESERVED_FOLDER);
    unlink_dir(&link);
}

#[test]
#[cfg(unix)]
fn symlink_to_app_data_is_refused() {
    let f = Fixture::without_store();
    let link = f.tmp.path().join("link");
    link_dir(&link, &f.app);
    assert_eq!(refuse(&f, &link), ERR_RESERVED_FOLDER);
    unlink_dir(&link);
}

#[test]
fn local_only_journal_gives_a_warning() {
    let f = Fixture::without_store();
    let mut j = f.journal();
    j.auto_key = Some("00".repeat(32));
    let warnings = validate_folder(&f.app, &[j], ID, &f.chosen).unwrap();
    assert!(warnings.contains(&FolderWarning::LocalOnly));
}

#[test]
fn prepare_creates_and_accepts_the_own_store() {
    let f = Fixture::without_store();
    assert!(prepare_store(&f.store, false, &RealIo).unwrap().created);
    assert!(!prepare_store(&f.store, false, &RealIo).unwrap().created);
    assert_eq!(f.manifest(), ExternalManifest::empty(ID));
    assert_eq!(temps(&f.store.dir()), 0);
}

#[test]
fn prepare_refuses_a_link_in_place_of_the_store() {
    let f = Fixture::without_store();
    let elsewhere = f.tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    link_dir(&f.store.dir(), &elsewhere);
    assert_eq!(
        prepare_store(&f.store, true, &RealIo).err().unwrap(),
        ERR_LINKED_STORE
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    unlink_dir(&f.store.dir());
}

#[test]
fn prepare_refuses_the_store_of_another_journal() {
    let f = Fixture::new();
    let text = fs::read_to_string(f.store.dir().join(MANIFEST_FILE)).unwrap();
    fs::write(
        f.store.dir().join(MANIFEST_FILE),
        text.replace(ID, "someoneelse"),
    )
    .unwrap();
    // A rebuild must not take over the store either.
    assert_eq!(
        prepare_store(&f.store, true, &RealIo).err().unwrap(),
        ERR_OTHER_JOURNAL
    );
}

#[test]
fn damaged_or_missing_manifest_needs_an_explicit_rebuild() {
    let f = Fixture::new();
    let name = f.published();
    let path = f.store.dir().join(MANIFEST_FILE);
    let hash = f.manifest().snapshots[0].sha256.clone();
    for damaged in [true, false] {
        if damaged {
            fs::write(&path, "{").unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        assert_eq!(
            prepare_store(&f.store, false, &RealIo).err().unwrap(),
            ERR_STORE_NEEDS_REPAIR
        );
        prepare_store(&f.store, true, &RealIo).unwrap();
        let rebuilt = f.manifest();
        assert_eq!(rebuilt.snapshots[0].file_name, name);
        assert_eq!(rebuilt.snapshots[0].sha256, hash);
    }
}

#[test]
fn failed_folder_test_leaves_nothing_behind() {
    let f = Fixture::without_store();
    for at in [Step::Copy, Step::Rename, Step::Delete] {
        assert!(prepare_store(&f.store, false, &fail_at(at)).is_err());
        if at != Step::Delete {
            assert!(!f.store.dir().exists(), "{at:?}");
        }
        let _ = fs::remove_dir_all(f.store.dir());
    }
}

// ── Catalog and outbox ────────────────────────────────────────────────────────────────

#[test]
fn external_manifest_has_no_private_fields() {
    let f = Fixture::new();
    f.published();
    let raw = fs::read_to_string(f.store.dir().join(MANIFEST_FILE)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let keys = |v: &serde_json::Value| -> BTreeSet<String> {
        v.as_object().unwrap().keys().cloned().collect()
    };
    let expected = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(
        keys(&json),
        expected(&["schema_version", "journal_id", "snapshots"])
    );
    assert_eq!(
        keys(&json["snapshots"][0]),
        expected(&["file_name", "created_at", "trigger", "byte_size", "sha256"])
    );
    // The details stay on this device.
    assert_eq!(list_catalog(&f.store)[0].meta.entry_count, Some(1));
}

#[test]
fn dedup_works_while_folder_is_offline() {
    let f = Fixture::new();
    fs::remove_dir_all(&f.chosen).unwrap();
    f.stage_manual();
    assert_eq!(f.publish(), CopyStatus::Unavailable);
    assert_eq!(
        f.stage(SnapshotTrigger::Lock),
        SnapshotOutcome::Skipped(SkipReason::Unchanged)
    );
    f.edit("second");
    assert_eq!(
        f.stage(SnapshotTrigger::Lock),
        SnapshotOutcome::Skipped(SkipReason::TooSoon)
    );
    assert_eq!(pending_count(&f.store), 1);
}

#[test]
fn outbox_limits_hold() {
    let f = Fixture::new();
    let names: Vec<_> = (0..MAX_PENDING_MANUAL)
        .map(|n| {
            f.edit(&format!("edit {n}"));
            f.stage_manual()
        })
        .collect();
    let error =
        stage_snapshot(f.db(), &f.store, &f.db_path, None, SnapshotTrigger::Manual).unwrap_err();
    assert_eq!(error, catalog::ERR_OUTBOX_FULL);
    assert_eq!(files(&f.store.outbox()), names.into_iter().collect());

    // Automatic snapshots replace each other, except one that a copy reads now.
    let automatic = |held: bool| {
        backdate(&f.store);
        f.edit("again");
        let name = name_of(&f.stage(SnapshotTrigger::Lock));
        let hold = held.then(|| CatalogGuard::lock(&f.store).hold(&name));
        (name, hold)
    };
    // Counts, because a name is free again after its file is gone.
    automatic(false);
    let (held, hold) = automatic(true);
    let (newest, _) = automatic(false);
    let now = files(&f.store.outbox());
    assert!(now.contains(&held) && now.contains(&newest));
    assert_eq!(now.len(), MAX_PENDING_MANUAL + 2);
    drop(hold);
    let (newest, _) = automatic(false);
    let now = files(&f.store.outbox());
    assert!(now.contains(&newest));
    assert_eq!(now.len(), MAX_PENDING_MANUAL + 1);
}

/// Moves every record two hours back, past the automatic interval.
fn backdate(store: &ExternalStore) {
    catalog::update(store, &RealIo, |c, _| {
        for e in &mut c.entries {
            e.meta.created_at -= chrono::Duration::hours(2);
        }
    })
    .unwrap();
}

#[test]
fn name_is_unique_after_publish_in_same_second() {
    let f = Fixture::new();
    let mut names = BTreeSet::new();
    for n in 0..4 {
        f.edit(&format!("edit {n}"));
        names.insert(f.published());
    }
    assert_eq!(names.len(), 4);
    assert_eq!(files(&f.store.dir()), names);
}

#[test]
fn unreadable_catalog_still_shows_pending_files_but_blocks_destructive_decisions() {
    let f = Fixture::new();
    let name = f.stage_manual();
    // A directory in place of the file causes a read error even as an administrator.
    let path = f.store.local_dir().join("catalog.json");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();

    let list = list_catalog(&f.store);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].meta.file_name, name);
    assert!(list[0].pending);
    assert!(waiting_count(&f.store).is_err());
    assert!(path.is_dir());
}

#[test]
fn unknown_outbox_file_and_damaged_catalog_lose_no_backup() {
    let f = Fixture::new();
    let name = f.stage_manual();
    fs::write(f.store.local_dir().join("catalog.json"), "{").unwrap();
    assert_eq!(pending_count(&f.store), 1);
    assert_eq!(f.publish(), CopyStatus::Published);
    assert_eq!(files(&f.store.dir()), set_of(&[&name]));
}

#[test]
fn changed_remote_hash_is_reported() {
    let f = Fixture::new();
    let name = f.published();
    let path = f.store.dir().join(MANIFEST_FILE);
    let hash = f.manifest().snapshots[0].sha256.clone();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace(&hash, &"0".repeat(64))).unwrap();
    assert_eq!(reconcile(&f.store, &RealIo), CopyStatus::Published);
    let list = list_catalog(&f.store);
    assert!(list[0].damaged && !list[0].meta.verified);
    assert_eq!(
        catalog::read(&f.store).find(&name).unwrap().sha256,
        Some(hash),
        "the catalog hash wins"
    );
}

#[test]
fn reconcile_does_not_open_sqlite() {
    let f = Fixture::new();
    // A real journal: an open would fill the details.
    let name = "backup-2024-05-01-10h00m00.db";
    fs::copy(&f.db_path, f.store.dir().join(name)).unwrap();
    reconcile(&f.store, &RealIo);
    let list = list_catalog(&f.store);
    assert_eq!(list[0].meta.file_name, name);
    assert_eq!(list[0].meta.trigger, SnapshotTrigger::Adopted);
    assert_eq!(list[0].meta.entry_count, None);
    assert_eq!(list[0].meta.db_schema_version, None);
    assert!(!list[0].meta.verified && !list[0].damaged);
}

#[test]
fn reconcile_drops_files_that_are_gone() {
    let f = Fixture::new();
    let name = f.published();
    fs::remove_file(f.store.dir().join(name)).unwrap();
    reconcile(&f.store, &RealIo);
    assert!(list_catalog(&f.store).is_empty());
}

#[test]
fn health_reports_an_unavailable_folder_without_a_path() {
    let f = Fixture::new();
    f.published();
    assert!(catalog_health(&f.store, &f.db_path).directory_accessible);
    fs::remove_dir_all(&f.chosen).unwrap();
    assert_eq!(f.publish(), CopyStatus::Unavailable);
    assert!(!catalog_health(&f.store, &f.db_path).directory_accessible);
    let overview = catalog_overview(&f.store);
    assert_eq!(overview.status, Some(CopyStatus::Unavailable));
    assert!(overview.last_copy_at.is_some());
}

// ── Copy ──────────────────────────────────────────────────────────────────────────────

#[test]
fn publish_moves_the_file_and_keeps_the_details() {
    let f = Fixture::new();
    let name = f.published();
    assert!(files(&f.store.outbox()).is_empty());
    assert_eq!(files(&f.store.dir()), set_of(&[&name]));
    assert_eq!(temps(&f.store.dir()), 0);
    let list = list_catalog(&f.store);
    assert!(!list[0].pending && list[0].meta.verified);
}

#[test]
fn a_fault_at_each_step_keeps_earlier_backups_and_the_outbox() {
    for at in [
        Step::Check,
        Step::Copy,
        Step::Flush,
        Step::Compare,
        Step::Rename,
        Step::Manifest,
    ] {
        let f = Fixture::new();
        let earlier = f.published();
        f.edit("second");
        let name = f.stage_manual();
        let status = publish_pending(&f.store, &f.db_path, true, &fail_at(at));
        assert_eq!(status, CopyStatus::Unavailable, "{at:?}");
        assert!(f.store.dir().join(&earlier).exists(), "{at:?}");
        assert!(f.store.outbox().join(&name).exists(), "{at:?}");
        assert_eq!(temps(&f.store.dir()), 0, "{at:?}");
        assert_eq!(pending_count(&f.store), 1, "{at:?}");

        // The next run completes the work and makes no second copy.
        assert_eq!(f.publish(), CopyStatus::Published, "{at:?}");
        assert_eq!(files(&f.store.dir()), set_of(&[&earlier, &name]), "{at:?}");
        assert_eq!(f.manifest().snapshots.len(), 2, "{at:?}");
    }
}

#[test]
fn a_damaged_copy_never_gets_the_final_name() {
    let f = Fixture::new();
    let name = f.stage_manual();
    let dir = f.store.dir();
    let io = Hook(move |step| {
        if step == Step::Compare {
            for e in fs::read_dir(&dir).unwrap().flatten() {
                if super::io::is_owned_temp(e.file_name().to_str().unwrap()) {
                    fs::write(e.path(), "damaged").unwrap();
                }
            }
        }
        Ok(())
    });
    let status = publish_pending(&f.store, &f.db_path, true, &io);
    assert_eq!(status, CopyStatus::Corrupt);
    assert!(files(&f.store.dir()).is_empty());
    assert!(f.store.outbox().join(name).exists());
}

#[test]
fn a_cancelled_copy_changes_nothing() {
    let f = Fixture::new();
    f.stage_manual();
    let before = fs::read(f.store.local_dir().join("catalog.json")).unwrap();
    assert_eq!(
        publish_pending(&f.store, &f.db_path, true, &Cancelled),
        CopyStatus::Cancelled
    );
    let after = fs::read(f.store.local_dir().join("catalog.json")).unwrap();
    assert_eq!(before, after);
    assert!(files(&f.store.dir()).is_empty());
}

#[test]
fn missing_store_is_not_recreated() {
    let f = Fixture::new();
    f.stage_manual();
    fs::remove_dir_all(f.store.dir()).unwrap();
    assert_eq!(f.publish(), CopyStatus::Unavailable);
    assert!(!f.store.dir().exists());

    // An empty folder, as a mount point without its drive.
    fs::create_dir(f.store.dir()).unwrap();
    assert_eq!(f.publish(), CopyStatus::NotOurStore);
    assert_eq!(fs::read_dir(f.store.dir()).unwrap().count(), 0);
    assert_eq!(pending_count(&f.store), 1);
}

#[test]
fn foreign_files_are_never_deleted() {
    let f = Fixture::new();
    let dir = f.store.dir();
    let foreign = [
        "notes.txt",
        "backup-notes.txt",
        "diary.db",
        ".fenmark-x.tmp",
        "other.tmp",
    ];
    for name in foreign {
        fs::write(dir.join(name), "mine").unwrap();
        set_age(&dir.join(name), Duration::from_secs(30 * 24 * 3600));
    }
    let old = format!(".fenmark-{}.tmp", "a".repeat(16));
    let new = format!(".fenmark-{}.tmp", "b".repeat(16));
    fs::write(dir.join(&old), "x").unwrap();
    fs::write(dir.join(&new), "x").unwrap();
    set_age(&dir.join(&old), Duration::from_secs(25 * 3600));

    f.published();
    assert!(!dir.join(&old).exists(), "an old own temporary file goes");
    assert!(dir.join(&new).exists(), "another device can still use it");
    let summary = clear_external(&f.store, &RealIo).unwrap();
    assert_eq!((summary.deleted, summary.failed), (1, 0));
    for name in foreign {
        assert!(dir.join(name).exists(), "{name}");
        assert!(delete_external(&f.store, name, &RealIo).is_err());
        assert!(dir.join(name).exists(), "{name}");
    }
    // The store still belongs to the journal.
    assert_eq!(f.manifest(), ExternalManifest::empty(ID));
}

/// Fills the store with one automatic snapshot for each of the last 40 days.
fn fill_with_old_backups(f: &Fixture) {
    let name = f.published();
    let source = f.store.dir().join(name);
    let now = chrono::Local::now();
    for day in 1..=40 {
        let at = now - chrono::Duration::days(day);
        let name = at.format("backup-%Y-%m-%d-%Hh%Mm%S.db").to_string();
        fs::copy(&source, f.store.dir().join(name)).unwrap();
    }
    reconcile(&f.store, &RealIo);
    assert_eq!(list_catalog(&f.store).len(), 41);
}

#[test]
fn retention_is_off_when_automatic_backups_are_off() {
    let f = Fixture::new();
    fill_with_old_backups(&f);
    f.edit("second");
    f.stage_manual();
    let status = publish_pending(&f.store, &f.db_path, false, &RealIo);
    assert_eq!(status, CopyStatus::Published);
    assert_eq!(files(&f.store.dir()).len(), 42);

    // Without a new copy there is no retention either.
    f.publish();
    assert_eq!(files(&f.store.dir()).len(), 42);

    f.edit("third");
    let newest = f.published();
    let left = files(&f.store.dir());
    assert!(left.len() < 42 && left.contains(&newest));
    // The unlisted test files have no known hash, so the manifest does not name them.
    assert!(f
        .manifest()
        .snapshots
        .iter()
        .all(|s| left.contains(&s.file_name)));
    assert_eq!(list_catalog(&f.store).len(), left.len());
}

#[test]
fn two_publishers_do_not_damage_each_other() {
    // Two devices with the same journal: one store, two app data folders.
    let f = Fixture::new();
    let other_app = f.tmp.path().join("other-app");
    let other = ExternalStore::new(&other_app, ID, &f.chosen).unwrap();
    f.stage_manual();
    f.edit("second");
    let trigger = SnapshotTrigger::Manual;
    stage_snapshot(f.db(), &other, &f.db_path, None, trigger).unwrap();
    let (store, db_path) = (&f.store, &f.db_path);
    std::thread::scope(|s| {
        let a = s.spawn(|| publish_pending(store, db_path, true, &RealIo));
        let b = s.spawn(|| publish_pending(&other, db_path, true, &RealIo));
        assert_eq!(a.join().unwrap(), CopyStatus::Published);
        assert_eq!(b.join().unwrap(), CopyStatus::Published);
    });
    reconcile(&f.store, &RealIo);
    reconcile(&other, &RealIo);
    assert_eq!(files(&f.store.dir()).len(), 2);
    assert_eq!(f.manifest().snapshots.len(), 2);
    for store in [&f.store, &other] {
        let list = list_catalog(store);
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|s| !s.damaged && !s.pending));
    }
}

#[test]
fn equal_size_and_name_are_not_enough_to_reuse_a_backup() {
    let f = Fixture::new();
    let name = f.stage_manual();
    let source = fs::read(f.store.outbox().join(&name)).unwrap();
    let mut different = source.clone();
    different[0] ^= 1;
    let dir = f.store.dir();
    fs::write(dir.join(&name), &different).unwrap();

    assert_eq!(f.publish(), CopyStatus::Published);
    assert_eq!(fs::read(dir.join(&name)).unwrap(), different);
    let mut names = files(&dir);
    assert!(names.remove(&name));
    assert_eq!(names.len(), 1);
    assert_eq!(fs::read(dir.join(names.first().unwrap())).unwrap(), source);
}

#[test]
fn same_name_from_another_device_gets_a_second_name() {
    let f = Fixture::new();
    let name = f.stage_manual();
    fs::write(f.store.dir().join(&name), "a different backup").unwrap();
    assert_eq!(f.publish(), CopyStatus::Published);
    assert_eq!(
        fs::read(f.store.dir().join(&name)).unwrap(),
        b"a different backup"
    );
    let list = list_catalog(&f.store);
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().filter(|s| s.meta.verified).count(), 1);
    assert!(list.iter().all(|s| !s.pending));
}

#[test]
fn store_swapped_for_junction_is_refused() {
    let f = Fixture::new();
    f.stage_manual();
    let elsewhere = f.tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let (dir, parked) = (f.store.dir(), f.tmp.path().join("parked"));
    let done = AtomicBool::new(false);
    // The swap happens after the store check, directly before the rename.
    let io = Hook(|step| {
        if step == Step::Rename && !done.swap(true, Ordering::SeqCst) {
            fs::rename(&dir, &parked).unwrap();
            link_dir(&dir, &elsewhere);
        }
        Ok(())
    });
    let status = publish_pending(&f.store, &f.db_path, true, &io);
    assert_eq!(status, CopyStatus::NotOurStore);
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(f.publish(), CopyStatus::NotOurStore);
    assert_eq!(pending_count(&f.store), 1);
    unlink_dir(&dir);
}

#[test]
fn delete_removes_waiting_and_copied_backups() {
    let f = Fixture::new();
    let copied = f.published();
    f.edit("second");
    let waiting = f.stage_manual();
    let hold = CatalogGuard::lock(&f.store).hold(&waiting);
    assert!(delete_external(&f.store, &waiting, &RealIo).is_err());
    drop(hold);
    delete_external(&f.store, &waiting, &RealIo).unwrap();
    delete_external(&f.store, &copied, &RealIo).unwrap();
    assert!(files(&f.store.dir()).is_empty() && files(&f.store.outbox()).is_empty());
    assert!(list_catalog(&f.store).is_empty() && f.manifest().snapshots.is_empty());
}

#[test]
fn clear_offline_empties_the_queue_and_reports_the_rest() {
    let f = Fixture::new();
    f.published();
    f.edit("second");
    f.stage_manual();
    fs::rename(&f.chosen, f.tmp.path().join("away")).unwrap();
    let summary = clear_external(&f.store, &RealIo).unwrap();
    assert!(summary.folder_unavailable);
    assert_eq!((summary.deleted, summary.failed), (1, 1));
    assert_eq!(pending_count(&f.store), 0);
    assert_eq!(list_catalog(&f.store).len(), 1);
}

#[test]
fn damaged_config_removes_no_orphans() {
    let f = Fixture::new();
    f.stage_manual();
    let config = f.app.join("config.json");
    fs::write(&config, "{").unwrap();
    assert!(clean_unregistered(&f.app).is_err());
    assert!(f.store.outbox().exists());

    fs::remove_file(&config).unwrap();
    save_journals(&f.app, &[f.journal()], ID).unwrap();
    clean_unregistered(&f.app).unwrap();
    assert!(f.store.outbox().exists());

    save_journals(&f.app, &[journal("other1", f.tmp.path())], "other1").unwrap();
    clean_unregistered(&f.app).unwrap();
    assert_eq!(waiting_count(&f.store), Ok(1), "nobody agreed to delete it");

    clear_external(&f.store, &RealIo).unwrap();
    clean_unregistered(&f.app).unwrap();
    assert!(!f.store.local_dir().exists());
    assert!(f.store.dir().exists(), "the selected folder is not touched");
}

// ── Staged reads ──────────────────────────────────────────────────────────────────────

#[test]
fn restore_from_external_uses_staged_copy() {
    let mut f = Fixture::new();
    let name = f.published();
    f.edit("second");
    let staged = stage_for_read(&f.store, &name, &RealIo).unwrap();
    // The folder goes away before the restore: only the local copy is necessary.
    fs::remove_dir_all(&f.chosen).unwrap();
    let safety = SafetyBackupsDir::from_path(f.app.join("safety").join(ID));
    let ctx = BackupContext::safety(&f.db_path, &safety, None, &[]);
    let outcome =
        restore_from_snapshot(f.db.take().unwrap(), &ctx, staged.dir(), staged.file_name());
    assert!(outcome.restored, "{:?}", outcome.error);
    let db = outcome.db.unwrap();
    assert_eq!(crate::db::get_all_entries(&db).unwrap().len(), 1);
    assert_eq!(files(safety.as_ref()).len(), 1, "safety snapshot");
}

#[test]
fn changed_external_file_is_refused() {
    let f = Fixture::new();
    let name = f.published();
    let path = f.store.dir().join(&name);
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert_eq!(
        stage_for_read(&f.store, &name, &RealIo).unwrap_err(),
        staged::ERR_CHANGED
    );
    assert!(list_catalog(&f.store)[0].damaged);
    assert_eq!(fs::read_dir(f.app.join("staging")).unwrap().count(), 0);
}

#[test]
fn staged_copy_is_removed_on_drop() {
    let f = Fixture::new();
    let copied = f.published();
    f.edit("second");
    let waiting = f.stage_manual();
    for name in [&copied, &waiting] {
        let staged = stage_for_read(&f.store, name, &RealIo).unwrap();
        let dir = staged.dir().to_owned();
        assert!(staged.path().is_file() && dir.starts_with(f.app.join("staging")));
        drop(staged);
        assert!(!dir.exists());
    }
}

#[test]
fn verification_fills_the_details_of_an_adopted_backup() {
    let f = Fixture::new();
    let name = f.published();
    forget_local(&f.store);
    reconcile(&f.store, &RealIo);
    assert_eq!(list_catalog(&f.store)[0].meta.entry_count, None);
    let staged = stage_for_read(&f.store, &name, &RealIo).unwrap();
    let meta: SnapshotMeta = verify_staged(f.db(), &f.store, &staged, &RealIo).unwrap();
    assert!(meta.verified);
    assert_eq!(meta.entry_count, Some(1));
    assert_eq!(meta.auth_slot_types, ["password"]);
}

#[test]
fn old_staging_is_cleaned_and_new_staging_stays() {
    let f = Fixture::new();
    let name = f.published();
    let staged = stage_for_read(&f.store, &name, &RealIo).unwrap();
    let foreign = f.app.join("staging").join("notes");
    fs::create_dir(&foreign).unwrap();
    clean_staging(&f.app, SystemTime::now());
    assert!(staged.path().exists());
    clean_staging(&f.app, SystemTime::now() + Duration::from_secs(25 * 3600));
    assert!(!staged.dir().exists());
    assert!(foreign.exists());
}

// ── Change of the folder ──────────────────────────────────────────────────────────────

fn default_of(f: &Fixture) -> BackupLocation {
    BackupLocation::Default(f.default_dir())
}

fn second_store(f: &Fixture) -> ExternalStore {
    let dir = f.tmp.path().join("second");
    fs::create_dir_all(&dir).unwrap();
    ExternalStore::new(&f.app, ID, &dir).unwrap()
}

fn begin(old: BackupLocation, new: BackupLocation, move_existing: bool) -> FolderChange {
    let old_unavailable = old
        .external()
        .is_some_and(|store| !store_answers(store, &RealIo));
    let options = ChangeOptions {
        move_existing,
        old_unavailable,
        ..ChangeOptions::default()
    };
    FolderChange::begin(old, new, options, &RealIo)
        .unwrap()
        .expect("same place")
}

fn run(old: BackupLocation, new: BackupLocation, move_existing: bool) -> ChangeReport {
    let mut change = begin(old, new, move_existing);
    change.copy_new(&RealIo).unwrap();
    assert!(change.is_complete());
    change.commit(|| Ok(())).unwrap();
    change.clean_old(&RealIo)
}

#[test]
fn change_from_default_to_external_moves_the_backups() {
    let f = Fixture::without_store();
    let name = f.default_snapshot();
    let report = run(
        default_of(&f),
        BackupLocation::External(f.store.clone()),
        true,
    );
    assert_eq!((report.moved, report.left), (1, 0));
    assert!(files(&f.default_dir()).is_empty());
    assert_eq!(files(&f.store.dir()), set_of(&[&name]));
    let list = list_catalog(&f.store);
    assert_eq!(list[0].meta.entry_count, Some(1), "the details move too");
    assert_eq!(f.manifest().snapshots.len(), 1);
    assert!(catalog::saved_canonical_dir(&f.store).is_some());
}

#[test]
fn change_from_external_to_external_moves_the_backups() {
    let f = Fixture::new();
    let name = f.published();
    let new = second_store(&f);
    let report = run(
        BackupLocation::External(f.store.clone()),
        BackupLocation::External(new.clone()),
        true,
    );
    assert_eq!((report.moved, report.left), (1, 0));
    assert!(files(&f.store.dir()).is_empty());
    assert_eq!(files(&new.dir()), set_of(&[&name]));
    assert_eq!(list_catalog(&new)[0].meta.entry_count, Some(1));
}

#[test]
fn change_from_external_to_default_moves_the_backups() {
    let f = Fixture::new();
    let name = f.published();
    let report = run(
        BackupLocation::External(f.store.clone()),
        default_of(&f),
        true,
    );
    assert_eq!((report.moved, report.left), (1, 0));
    assert!(files(&f.store.dir()).is_empty());
    let list = list_snapshots(&f.default_dir()).unwrap();
    assert_eq!(list[0].file_name, name);
    assert_eq!(list[0].trigger, SnapshotTrigger::Manual);
    assert!(list[0].verified);
    assert!(!f.store.local_dir().exists());
}

#[test]
fn change_without_a_move_leaves_the_old_backups() {
    let f = Fixture::without_store();
    let name = f.default_snapshot();
    let report = run(
        default_of(&f),
        BackupLocation::External(f.store.clone()),
        false,
    );
    assert_eq!(report, ChangeReport::default());
    assert_eq!(files(&f.default_dir()), set_of(&[&name]));
    assert!(files(&f.store.dir()).is_empty());
}

#[test]
fn an_empty_store_is_removed_with_its_macos_sidecar_file() {
    let f = Fixture::new();
    fs::write(f.store.dir().join("._manifest.json"), b"attributes").unwrap();
    remove_empty_store(&f.store);
    assert!(!f.store.dir().exists());
}

#[test]
fn a_store_with_another_file_stays() {
    for name in ["notes.txt", "._notes.txt"] {
        let f = Fixture::new();
        fs::write(f.store.dir().join(name), b"text").unwrap();
        remove_empty_store(&f.store);
        assert!(f.store.dir().join(name).exists(), "{name}");
        assert!(f.store.dir().join(MANIFEST_FILE).exists(), "{name}");
    }
}

#[test]
fn failure_in_the_middle_keeps_the_old_location() {
    let f = Fixture::without_store();
    let first = f.default_snapshot();
    f.edit("second");
    let second = f.default_snapshot();
    let mut change = begin(
        default_of(&f),
        BackupLocation::External(f.store.clone()),
        true,
    );
    let renames = AtomicUsize::new(0);
    let io = Hook(|step| {
        if step == Step::Rename && renames.fetch_add(1, Ordering::SeqCst) == 1 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    });
    assert!(change.copy_new(&io).is_err());
    assert_eq!(files(&f.store.dir()).len(), 1);
    change.roll_back(&RealIo);
    assert!(!f.store.dir().exists(), "the new store was empty before");
    assert_eq!(files(&f.default_dir()), set_of(&[&first, &second]));
}

#[test]
fn failed_save_keeps_the_old_catalog() {
    let f = Fixture::new();
    f.published();
    let change = begin(
        BackupLocation::External(f.store.clone()),
        BackupLocation::External(second_store(&f)),
        false,
    );
    assert!(change.commit(|| Err("disk".into())).is_err());
    assert_eq!(list_catalog(&f.store).len(), 1);
}

#[test]
fn old_store_offline_lets_the_user_continue() {
    let f = Fixture::new();
    f.published();
    f.edit("second");
    let waiting = f.stage_manual();
    let away = f.tmp.path().join("away");
    fs::rename(&f.chosen, &away).unwrap();
    let report = run(
        BackupLocation::External(f.store.clone()),
        default_of(&f),
        true,
    );
    assert!(report.old_unavailable);
    assert_eq!(report.moved, 0);
    assert_eq!(files(&f.default_dir()), set_of(&[&waiting]));
    assert_eq!(files(&away.join(format!("fenmark-{ID}"))).len(), 1);
}

#[test]
fn same_store_alias_changes_nothing() {
    let f = Fixture::new();
    let name = f.published();
    let alias = f.tmp.path().join("alias");
    link_dir(&alias, &f.chosen);
    let same = ExternalStore::new(&f.app, ID, &alias).unwrap();
    let change = FolderChange::begin(
        BackupLocation::External(f.store.clone()),
        BackupLocation::External(same),
        ChangeOptions {
            move_existing: true,
            ..ChangeOptions::default()
        },
        &RealIo,
    )
    .unwrap();
    assert!(change.is_none());
    assert_eq!(files(&f.store.dir()), set_of(&[&name]));
    assert_eq!(temps(&f.store.dir()), 0);
    unlink_dir(&alias);
}

#[test]
fn snapshot_during_change_is_kept() {
    let f = Fixture::without_store();
    let first = f.default_snapshot();
    let mut change = begin(
        default_of(&f),
        BackupLocation::External(f.store.clone()),
        true,
    );
    change.copy_new(&RealIo).unwrap();
    f.edit("second");
    let second = f.default_snapshot();
    assert!(!change.is_complete());
    change.copy_new(&RealIo).unwrap();
    assert!(change.is_complete());
    change.commit(|| Ok(())).unwrap();
    assert_eq!(change.clean_old(&RealIo).moved, 2);
    assert_eq!(files(&f.store.dir()), set_of(&[&first, &second]));
    assert_eq!(list_catalog(&f.store).len(), 2);
}

#[test]
fn rollback_keeps_files_that_existed() {
    let f = Fixture::new();
    // The same backup is already in the store, from an earlier use of the folder.
    let same = f.default_snapshot();
    fs::copy(f.default_dir().join(&same), f.store.dir().join(&same)).unwrap();
    f.edit("second");
    let new = f.default_snapshot();
    let mut change = begin(
        default_of(&f),
        BackupLocation::External(f.store.clone()),
        true,
    );
    change.copy_new(&RealIo).unwrap();
    assert_eq!(files(&f.store.dir()), set_of(&[&same, &new]));
    change.roll_back(&RealIo);
    assert_eq!(files(&f.store.dir()), set_of(&[&same]));
    assert_eq!(files(&f.default_dir()), set_of(&[&same, &new]));
}

#[test]
fn pending_files_survive_change() {
    for to_default in [true, false] {
        let f = Fixture::new();
        let name = f.stage_manual();
        let new = if to_default {
            default_of(&f)
        } else {
            BackupLocation::External(second_store(&f))
        };
        run(BackupLocation::External(f.store.clone()), new, false);
        if to_default {
            assert_eq!(files(&f.default_dir()), set_of(&[&name]));
        } else {
            let new = second_store(&f);
            assert_eq!(pending_count(&new), 1);
            let status = publish_pending(&new, &f.db_path, true, &RealIo);
            assert_eq!(status, CopyStatus::Published);
            assert_eq!(files(&new.dir()), set_of(&[&name]));
        }
    }
}

#[test]
fn damaged_backup_stays_in_the_old_store() {
    let f = Fixture::new();
    let name = f.published();
    fs::write(f.store.dir().join(&name), "damaged").unwrap();
    let new = second_store(&f);
    let report = run(
        BackupLocation::External(f.store.clone()),
        BackupLocation::External(new.clone()),
        true,
    );
    assert_eq!((report.moved, report.left), (0, 1));
    assert!(f.store.dir().join(&name).exists());
    assert!(files(&new.dir()).is_empty());
}

#[test]
fn messages_have_no_path_and_no_reserved_words() {
    // `mapTauriError` replaces messages with these words.
    let messages = [
        CopyStatus::Unavailable.message(),
        CopyStatus::NotOurStore.message(),
        CopyStatus::Denied.message(),
        CopyStatus::Corrupt.message(),
        CopyStatus::Cancelled.message(),
        ERR_NOT_A_FOLDER,
        ERR_PORTAL_FOLDER,
        ERR_RESERVED_FOLDER,
        ERR_LINKED_STORE,
        ERR_OTHER_JOURNAL,
        ERR_STORE_NEEDS_REPAIR,
        catalog::ERR_OUTBOX_FULL,
        staged::ERR_CHANGED,
    ];
    for message in messages {
        let lower = message.to_lowercase();
        assert!(!lower.starts_with("failed to"), "{message}");
        assert!(!lower.contains("schema") && !lower.contains("sqlite"));
        assert!(!lower.contains('/') && !lower.contains('\\'));
    }
}

// ── Slow drives and unreadable local data ─────────────────────────────────────────────

/// Counts the flushes, because each one is the only sign of progress on a slow drive.
#[derive(Default)]
struct CountFlushes(AtomicUsize);

impl StoreIo for CountFlushes {
    fn before(&self, step: Step) -> io::Result<()> {
        if step == Step::Flush {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[test]
fn a_large_copy_is_flushed_in_parts() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("large");
    fs::write(&from, vec![7u8; 20 * 1024 * 1024]).unwrap();
    let io = CountFlushes::default();
    super::io::copy_verified(&from, &tmp.path().join("copy"), &io).unwrap();
    assert_eq!(io.0.load(Ordering::SeqCst), 3);
}

#[test]
fn a_damaged_backup_is_not_a_good_one_in_the_health() {
    let f = Fixture::new();
    let name = f.published();
    fs::write(f.store.dir().join(&name), "damaged").unwrap();
    reconcile(&f.store, &RealIo);
    assert!(list_catalog(&f.store)[0].damaged);
    let health = catalog_health(&f.store, &f.db_path);
    assert_eq!((health.snapshot_count, health.newest_created_at), (0, None));
}
