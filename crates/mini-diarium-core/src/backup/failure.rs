//! The last failed user backup of a journal, kept in app data.
//!
//! The manifest also has this record, but it is in the backups folder. When that folder is
//! read-only or full, the failure and its record are lost together. App data is usually still
//! writable then. A selected folder does not need this: its catalog is already in app data.
//!
//! Each backups folder of a journal has its own record: `<journal key>/<hash of the folder>.json`.
//! After a journal move, the old failure says nothing about the new folder. A backup that started
//! before the move and ends after it cannot change the record of the new folder either.
//!
//! The file holds a time and a trigger. It never holds a path or an error text, for the reason
//! given at [`BackupFailure`].

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::Utc;
use log::warn;
use sha2::{Digest, Sha256};

use super::external::io::{write_replace, RealIo};
use super::{journal_key, lifecycle, BackupFailure, SnapshotOutcome, SnapshotTrigger};

const FAILURES_DIR: &str = "backup-failures";

#[derive(Debug, Clone)]
pub struct FailureRecord {
    app: PathBuf,
    key: String,
    folder: String,
}

impl FailureRecord {
    /// Names the record of a registered journal and its backups folder, without any I/O.
    pub fn new(app: &Path, journal_id: &str, backups_dir: &Path) -> Result<Self, String> {
        Ok(Self {
            app: app.to_owned(),
            key: journal_key(Some(journal_id))?,
            folder: hex::encode(Sha256::digest(backups_dir.to_string_lossy().as_bytes())),
        })
    }

    fn dir(&self) -> PathBuf {
        self.app.join(FAILURES_DIR).join(&self.key)
    }

    fn file_name(&self) -> String {
        format!("{}.json", self.folder)
    }

    /// Records the result of one user backup: a failure is saved, a new snapshot removes the
    /// record, and a skipped snapshot changes nothing.
    ///
    /// Call it while the lock that serializes backups and the removal of a journal is held.
    /// Without that, a late backup could write the record of a removed journal again.
    pub fn observe(&self, result: &Result<SnapshotOutcome, String>, trigger: SnapshotTrigger) {
        match result {
            Ok(SnapshotOutcome::Created(_)) => self.clear(),
            Ok(SnapshotOutcome::Skipped(_)) => {}
            Err(_) => {
                let failure = BackupFailure {
                    at: Utc::now(),
                    trigger,
                };
                if !self.journal_is_gone() && self.save(&failure).is_err() {
                    warn!("The failed backup could not be recorded in app data");
                }
            }
        }
    }

    /// `false` when the configuration cannot be read: a possible leftover file is better than
    /// a hidden failure.
    fn journal_is_gone(&self) -> bool {
        lifecycle::live_keys(&self.app).is_ok_and(|live| !live.contains(&self.key))
    }

    fn save(&self, failure: &BackupFailure) -> io::Result<()> {
        let dir = self.dir();
        fs::create_dir_all(&dir)?;
        let json = serde_json::to_vec(failure)?;
        write_replace(&dir, &self.file_name(), &json, &RealIo)
    }

    /// The recorded failure, or `None` when there is none or the file is damaged.
    pub fn latest(&self) -> Option<BackupFailure> {
        let raw = fs::read(self.dir().join(self.file_name())).ok()?;
        serde_json::from_slice(&raw).ok()
    }

    /// Removes the record.
    pub fn clear(&self) {
        if let Err(e) = fs::remove_file(self.dir().join(self.file_name())) {
            if e.kind() != io::ErrorKind::NotFound {
                warn!("The record of a failed backup could not be removed");
            }
        }
    }

    /// Removes the records of a removed journal, for all its folders.
    pub fn forget_journal(app: &Path, journal_id: &str) {
        let Ok(key) = journal_key(Some(journal_id)) else {
            return;
        };
        if let Err(e) = fs::remove_dir_all(app.join(FAILURES_DIR).join(key)) {
            if e.kind() != io::ErrorKind::NotFound {
                warn!("The records of failed backups could not be removed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{SkipReason, SnapshotMeta};
    use super::*;

    fn app_with_journal(id: &str) -> tempfile::TempDir {
        let app = tempfile::tempdir().unwrap();
        fs::write(
            app.path().join("config.json"),
            format!(r#"{{"journals":[{{"id":"{id}","name":"Private name","path":"."}}]}}"#),
        )
        .unwrap();
        app
    }

    fn record_of(app: &Path, id: &str) -> FailureRecord {
        FailureRecord::new(app, id, Path::new("D:/private/backups")).unwrap()
    }

    fn failed() -> Result<SnapshotOutcome, String> {
        Err("cannot write D:/private/path".into())
    }

    fn created() -> Result<SnapshotOutcome, String> {
        Ok(SnapshotOutcome::Created(Box::new(SnapshotMeta {
            file_name: "backup-1.db".into(),
            created_at: Utc::now(),
            trigger: SnapshotTrigger::Lock,
            byte_size: 1,
            sqlite_change_counter: None,
            db_schema_version: None,
            app_version: None,
            entry_count: None,
            entry_date_range: None,
            auth_slot_types: Vec::new(),
            verified: true,
        })))
    }

    #[test]
    fn a_failure_is_kept_until_it_is_cleared() {
        let app = app_with_journal("a1");
        let record = record_of(app.path(), "a1");
        assert!(record.latest().is_none());

        record.observe(&failed(), SnapshotTrigger::Lock);
        record.observe(
            &Ok(SnapshotOutcome::Skipped(SkipReason::TooSoon)),
            SnapshotTrigger::Unlock,
        );
        // A new value stands for a restarted app.
        let restarted = record_of(app.path(), "a1");
        assert_eq!(restarted.latest().unwrap().trigger, SnapshotTrigger::Lock);

        restarted.clear();
        restarted.clear();
        assert!(record.latest().is_none());
    }

    #[test]
    fn a_failure_counts_only_for_its_own_folder() {
        let app = app_with_journal("a1");
        let old = record_of(app.path(), "a1");
        let new = FailureRecord::new(app.path(), "a1", Path::new("E:/new")).unwrap();
        old.observe(&failed(), SnapshotTrigger::Lock);
        assert!(new.latest().is_none());

        // A late backup in the old folder does not hide a failure in the new one.
        new.observe(&failed(), SnapshotTrigger::Unlock);
        old.observe(&failed(), SnapshotTrigger::Lock);
        assert_eq!(new.latest().unwrap().trigger, SnapshotTrigger::Unlock);
        old.observe(&created(), SnapshotTrigger::Lock);
        assert!(old.latest().is_none() && new.latest().is_some());

        old.observe(&failed(), SnapshotTrigger::Lock);
        FailureRecord::forget_journal(app.path(), "a1");
        FailureRecord::forget_journal(app.path(), "a1");
        assert!(old.latest().is_none() && new.latest().is_none());
    }

    #[test]
    fn the_file_holds_no_path_name_or_error_text() {
        let app = app_with_journal("a1");
        let record = record_of(app.path(), "a1");
        record.observe(&failed(), SnapshotTrigger::Manual);
        let raw = fs::read_to_string(record.dir().join(record.file_name())).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let mut keys: Vec<_> = value.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["at", "trigger"]);
        assert!(!raw.contains("private") && !raw.contains("Private"));
    }

    #[test]
    fn a_removed_journal_gets_no_record_and_a_damaged_configuration_does_not_hide_one() {
        let app = app_with_journal("a1");
        let removed = record_of(app.path(), "b2");
        removed.observe(&failed(), SnapshotTrigger::Lock);
        assert!(removed.latest().is_none());

        fs::write(app.path().join("config.json"), "{").unwrap();
        removed.observe(&failed(), SnapshotTrigger::Lock);
        assert!(removed.latest().is_some());
    }

    #[test]
    fn a_damaged_record_is_no_failure() {
        let app = app_with_journal("a1");
        let record = record_of(app.path(), "a1");
        record.observe(&failed(), SnapshotTrigger::Lock);
        fs::write(record.dir().join(record.file_name()), "{").unwrap();
        assert!(record.latest().is_none());
    }
}
