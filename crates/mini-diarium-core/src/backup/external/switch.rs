//! A change between two locations for the user backups of one journal.
//!
//! The caller drives the change, because only it knows the journal locks:
//!
//! 1. [`FolderChange::begin`] and [`FolderChange::copy_new`] run without locks and can be slow.
//! 2. Under the locks, [`FolderChange::is_complete`] finds a snapshot that appeared during the
//!    copy. If there is one, release the locks and copy again.
//! 3. [`FolderChange::commit`] runs under the same locks and uses local files only.
//! 4. [`FolderChange::clean_old`] runs after a commit, [`FolderChange::roll_back`] after any
//!    error before it. Both touch only the files that this change recorded.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::Utc;

use super::catalog::{
    self, write_manifest, Catalog, CatalogGuard, Entry, ExternalFile, LastResult,
};
use super::io::{
    fingerprint, is_plain_file, step, temp_name, CopyStatus, Step, StoreIo, TempGuard,
};
use super::publish::{check_store, forget_local, place, remove_file, sweep_temps, Target};
use super::setup::{prepare_store, remove_empty_store, PreparedStore};
use super::ExternalStore;
use crate::backup::{delete_snapshot, manifest, FsSnapshotStore};

/// Where the user backups of a journal are, or will be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupLocation {
    /// The folder beside the journal.
    Default(PathBuf),
    External(ExternalStore),
}

impl BackupLocation {
    fn dir(&self) -> PathBuf {
        match self {
            Self::Default(dir) => dir.clone(),
            Self::External(store) => store.dir(),
        }
    }

    pub fn external(&self) -> Option<&ExternalStore> {
        match self {
            Self::Default(_) => None,
            Self::External(store) => Some(store),
        }
    }
}

struct Source {
    entry: Entry,
    path: PathBuf,
}

struct Record {
    /// Name in the old location.
    old_name: String,
    /// The file came from the outbox and not from the old store.
    was_pending: bool,
    /// This change created the file; otherwise the same file was already there.
    created: bool,
    entry: Entry,
}

/// The result of a change, for the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ChangeReport {
    pub moved: usize,
    /// Backups that stay in the old folder because they are damaged or could not be deleted.
    pub left: usize,
    /// The old folder did not answer, so all its backups stay there.
    pub old_unavailable: bool,
}

/// What the caller knows and wants for a [`FolderChange`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ChangeOptions {
    /// Copy the existing backups and delete them from the old location afterwards.
    pub move_existing: bool,
    /// Accept a store with a missing or damaged manifest and write a new one.
    pub rebuild: bool,
    /// The old external folder does not answer (see [`super::store_answers`]), so nothing in
    /// this change may touch it. The caller finds out, because only it has a time limit.
    pub old_unavailable: bool,
}

pub struct FolderChange {
    old: BackupLocation,
    new: BackupLocation,
    move_existing: bool,
    old_unavailable: bool,
    prepared: Option<PreparedStore>,
    records: Vec<Record>,
    left: HashSet<String>,
}

impl FolderChange {
    /// Prepares the new location. `Ok(None)` means that both are the same place, for example
    /// through a mapped drive and its network path, so there is nothing to change.
    pub fn begin(
        old: BackupLocation,
        new: BackupLocation,
        options: ChangeOptions,
        io: &dyn StoreIo,
    ) -> Result<Option<Self>, String> {
        let ChangeOptions {
            move_existing,
            rebuild,
            old_unavailable,
        } = options;
        if old == new {
            return Ok(None);
        }
        if io.cancelled() {
            return Err(CopyStatus::Cancelled.into());
        }
        let prepared = match &new {
            BackupLocation::External(store) => Some(prepare_store(store, rebuild, io)?),
            BackupLocation::Default(dir) => {
                fs::create_dir_all(dir).map_err(CopyStatus::from)?;
                None
            }
        };
        // A folder that this call created cannot be the old one.
        if let (false, Some(from), Some(to)) = (old_unavailable, old.external(), &prepared) {
            if !to.created
                && same_place(&from.dir(), &to.canonical, io).map_err(CopyStatus::from)?
            {
                return Ok(None);
            }
        }
        Ok(Some(Self {
            old,
            new,
            move_existing,
            old_unavailable,
            prepared,
            records: Vec::new(),
            left: HashSet::new(),
        }))
    }

    /// The backups that belong in the new location now. Local data only.
    fn sources(&self) -> Vec<Source> {
        let mut sources = Vec::new();
        match &self.old {
            BackupLocation::Default(dir) if self.move_existing => {
                let store = FsSnapshotStore::new(dir);
                for meta in manifest::load_reconciled(dir, &store).snapshots {
                    sources.push(Source {
                        path: dir.join(&meta.file_name),
                        entry: Entry {
                            meta,
                            sha256: None,
                            pending: false,
                            damaged: false,
                        },
                    });
                }
            }
            BackupLocation::Default(_) => {}
            BackupLocation::External(store) => {
                for entry in catalog::read(store).entries {
                    let wanted = if entry.pending {
                        // A new external store gets the outbox from the next worker run.
                        self.new.external().is_none()
                    } else {
                        self.move_existing && !self.old_unavailable
                    };
                    if wanted {
                        let dir = if entry.pending {
                            store.outbox()
                        } else {
                            store.dir()
                        };
                        sources.push(Source {
                            path: dir.join(&entry.meta.file_name),
                            entry,
                        });
                    }
                }
            }
        }
        sources
    }

    fn todo(&self) -> Vec<Source> {
        let mut sources = self.sources();
        sources.retain(|s| {
            let name = &s.entry.meta.file_name;
            !self.left.contains(name) && self.records.iter().all(|r| r.old_name != *name)
        });
        sources
    }

    /// Whether every backup is copied. Local, so the caller may hold the journal locks.
    pub fn is_complete(&self) -> bool {
        self.todo().is_empty()
    }

    /// Copies each backup that is not in the new location yet.
    pub fn copy_new(&mut self, io: &dyn StoreIo) -> Result<(), String> {
        self.copy_all(io).map_err(String::from)
    }

    fn copy_all(&mut self, io: &dyn StoreIo) -> Result<(), CopyStatus> {
        let dir = self.new.dir();
        sweep_temps(&dir, SystemTime::now());
        let waiting: Vec<String> = self
            .old
            .external()
            .map(|store| {
                let catalog = catalog::read(store);
                catalog
                    .pending()
                    .map(|e| e.meta.file_name.clone())
                    .collect()
            })
            .unwrap_or_default();
        for source in self.todo() {
            let entry = source.entry;
            let old_name = entry.meta.file_name.clone();
            if entry.damaged && !entry.pending {
                self.left.insert(old_name);
                continue;
            }
            match is_plain_file(&source.path) {
                Ok(true) => {}
                Ok(false) => {
                    self.left.insert(old_name);
                    continue;
                }
                // Retention or the user deleted it since the list was made.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.left.insert(old_name);
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
            let records = &self.records;
            let placed = place(
                &source.path,
                &old_name,
                entry.meta.created_at,
                entry.sha256.as_deref(),
                &Target {
                    dir: &dir,
                    external: self.new.external().is_some(),
                    taken: &|n| {
                        waiting.iter().any(|w| w == n)
                            || records.iter().any(|r| r.entry.meta.file_name == n)
                    },
                },
                io,
            );
            let placed = match placed {
                Ok(placed) => placed,
                Err(CopyStatus::Corrupt)
                    if entry.sha256.is_some()
                        && entry.sha256 != Some(fingerprint(&source.path, io)?.sha256) =>
                {
                    self.left.insert(old_name);
                    continue;
                }
                Err(e) => return Err(e),
            };
            let was_pending = entry.pending;
            let mut entry = Entry {
                sha256: Some(placed.print.sha256),
                pending: false,
                damaged: false,
                meta: entry.meta,
            };
            entry.meta.file_name = placed.file_name;
            entry.meta.byte_size = placed.print.size;
            self.records.push(Record {
                old_name,
                was_pending,
                created: placed.created,
                entry,
            });
        }
        if let BackupLocation::External(store) = &self.new {
            let files = || {
                self.records
                    .iter()
                    .filter_map(|r| ExternalFile::from_entry(&r.entry))
                    .collect()
            };
            write_manifest(&dir, store.journal_id(), files, io)?;
        }
        Ok(())
    }

    /// Makes the new location the current one. `save` writes the configuration.
    ///
    /// Run it under the locks of the last [`Self::is_complete`], and cancel every other
    /// operation on the old store first. On an error the old location is still the current one.
    pub fn commit(&self, save: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        const ERR: &str = "The backup list could not be saved";
        match &self.new {
            BackupLocation::External(store) => {
                let before = CatalogGuard::lock(store).try_load().map_err(|_| ERR)?;
                let mut after = Catalog {
                    entries: before.pending().cloned().collect(),
                    last_failure: before.last_failure.clone(),
                    canonical_dir: self
                        .prepared
                        .as_ref()
                        .map(|p| p.canonical.to_string_lossy().into_owned()),
                    last_result: Some(LastResult {
                        at: Utc::now(),
                        status: CopyStatus::Published,
                    }),
                    last_copy_at: (!self.records.is_empty()).then(Utc::now),
                    ..Catalog::default()
                };
                after
                    .entries
                    .extend(self.records.iter().map(|r| r.entry.clone()));
                CatalogGuard::lock(store).save(&after).map_err(|_| ERR)?;
                let saved = save();
                if saved.is_err() {
                    let _ = CatalogGuard::lock(store).save(&before);
                }
                saved
            }
            BackupLocation::Default(dir) => {
                let mut list = manifest::load_reconciled(dir, &FsSnapshotStore::new(dir));
                for record in &self.records {
                    let name = &record.entry.meta.file_name;
                    list.snapshots.retain(|s| s.file_name != *name);
                    list.snapshots.push(record.entry.meta.clone());
                }
                manifest::save(dir, &list.sorted()).map_err(|_| ERR)?;
                save()?;
                if let BackupLocation::External(old) = &self.old {
                    forget_local(old);
                }
                Ok(())
            }
        }
    }

    /// Deletes the moved files from the old location. A file that stays is counted, not lost.
    pub fn clean_old(&self, io: &dyn StoreIo) -> ChangeReport {
        let mut report = ChangeReport {
            old_unavailable: self.move_existing && self.old_unavailable,
            ..ChangeReport::default()
        };
        if self.old_unavailable {
            return report;
        }
        report.left = self
            .left
            .iter()
            .filter(|name| is_plain_file(&self.old.dir().join(name)).unwrap_or(false))
            .count();
        let moved: Vec<_> = self.records.iter().filter(|r| !r.was_pending).collect();
        report.moved = moved.len();
        if moved.is_empty() {
            return report;
        }
        let names = moved
            .iter()
            .map(|r| (r.old_name.as_str(), r.entry.sha256.as_deref()));
        report.left += delete_recorded(&self.old, names, io);
        report
    }

    /// Removes what this change created in the new location. Files that were there before stay.
    pub fn roll_back(&self, io: &dyn StoreIo) {
        let created = self
            .records
            .iter()
            .filter(|r| r.created)
            .map(|r| (r.entry.meta.file_name.as_str(), r.entry.sha256.as_deref()));
        if delete_recorded(&self.new, created, io) > 0 {
            log::warn!("Some copies in the new backup folder could not be removed");
        }
        if let (BackupLocation::External(store), Some(p)) = (&self.new, &self.prepared) {
            if p.created {
                remove_empty_store(store);
            }
        }
    }
}

/// Deletes files by name and content. Returns how many stay.
fn delete_recorded<'a>(
    place: &BackupLocation,
    files: impl Iterator<Item = (&'a str, Option<&'a str>)>,
    io: &dyn StoreIo,
) -> usize {
    let dir = place.dir();
    let mut left = 0;
    let ready = place
        .external()
        .is_none_or(|store| check_store(store, io).is_ok());
    for (name, hash) in files {
        let unchanged = || {
            ready
                && fingerprint(&dir.join(name), io)
                    .is_ok_and(|print| Some(print.sha256.as_str()) == hash)
        };
        let deleted = unchanged()
            && match place {
                BackupLocation::Default(dir) => delete_snapshot(dir, name).is_ok(),
                BackupLocation::External(_) => remove_file(&dir, name, io).is_ok(),
            };
        left += usize::from(!deleted);
    }
    if let (true, Some(store)) = (ready, place.external()) {
        // Without own records this only drops the records of the deleted files.
        let _ = write_manifest(&dir, store.journal_id(), Vec::new, io);
    }
    left
}

/// Whether two store folders are one folder. A network folder can have two canonical paths,
/// so a test file decides when the paths differ. It goes into the new store, because setup
/// proved that a write is possible there, and the old one can be read-only.
///
/// Every error stops the change: the cleanup of the old folder deletes files, so "different"
/// must be a fact.
fn same_place(old: &Path, new: &Path, io: &dyn StoreIo) -> std::io::Result<bool> {
    step(io, Step::Check)?;
    if old.canonicalize()? == new {
        return Ok(true);
    }
    let name = temp_name();
    let probe = new.join(&name);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    let _remove = TempGuard::new(probe);
    old.join(&name).try_exists()
}
