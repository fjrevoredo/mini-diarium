//! The local catalog and outbox, and the reduced manifest in the selected folder.
//!
//! The catalog holds the same private details as the manifest of a default store (counts and
//! date range), so it stays in app data. The external manifest has no field for them.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Local, Utc};
use log::warn;
use serde::{Deserialize, Serialize};

use super::io::{
    is_owned_snapshot, is_plain_file, step, write_replace, CopyStatus, RealIo, Step, StoreIo,
};
use super::ExternalStore;
use crate::backup::policy::{BackupFailure, BackupHealth, SnapshotMeta, SnapshotTrigger};
use crate::backup::store::{self, FsSnapshotStore, SnapshotStore};
use crate::backup::{
    policy_for, should_snapshot, summarize_health, write_snapshot, BackupContext, SnapshotDecision,
    SnapshotOutcome, StoreKind, MANIFEST_FILE,
};
use crate::db::DatabaseConnection;

const CATALOG_FILE: &str = "catalog.json";
const SCHEMA_VERSION: u32 = 1;
/// Manual snapshots that may wait for the folder. The newest automatic one waits as well.
pub(crate) const MAX_PENDING_MANUAL: usize = 5;
/// A manifest is a few hundred bytes for each snapshot. The cap bounds what a damaged or
/// foreign file in a shared folder can make the app read.
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) const ERR_OUTBOX_FULL: &str =
    "The backup folder is not available and too many backups wait for it";

// ── Catalog ───────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    #[serde(flatten)]
    pub meta: SnapshotMeta,
    /// SHA-256 of the file as the app wrote or verified it.
    #[serde(default)]
    pub sha256: Option<String>,
    /// The file is in the outbox and not in the selected folder yet.
    #[serde(default)]
    pub pending: bool,
    /// The file in the selected folder is not the one the catalog knows.
    #[serde(default)]
    pub damaged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LastResult {
    pub at: DateTime<Utc>,
    pub status: CopyStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Catalog {
    pub schema_version: u32,
    pub entries: Vec<Entry>,
    /// The last snapshot that could not be written locally.
    #[serde(default)]
    pub last_failure: Option<BackupFailure>,
    /// The last contact with the selected folder.
    #[serde(default)]
    pub last_result: Option<LastResult>,
    #[serde(default)]
    pub last_copy_at: Option<DateTime<Utc>>,
    /// The resolved store folder, saved by setup so that the location guards need no I/O on
    /// the selected folder.
    #[serde(default)]
    pub canonical_dir: Option<String>,
}

impl Catalog {
    pub(crate) fn metas(&self) -> Vec<SnapshotMeta> {
        self.entries
            .iter()
            .filter(|e| !e.damaged)
            .map(|e| e.meta.clone())
            .collect()
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.meta.file_name == name)
    }

    pub(crate) fn find_mut(&mut self, name: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.meta.file_name == name)
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.entries.retain(|e| e.meta.file_name != name);
    }

    pub(crate) fn published(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.pending)
    }

    pub(crate) fn pending(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.pending)
    }
}

/// Outbox files that an operation writes or reads now, with the number of users. The mutex
/// around it also serializes every catalog change. It is a leaf lock: code that holds it takes
/// no journal lock and does no I/O on the selected folder.
static CATALOGS: Mutex<Option<HashMap<PathBuf, usize>>> = Mutex::new(None);

pub(crate) struct CatalogGuard<'a> {
    store: &'a ExternalStore,
    in_use: MutexGuard<'static, Option<HashMap<PathBuf, usize>>>,
    dropped: Vec<String>,
}

impl<'a> CatalogGuard<'a> {
    pub(crate) fn lock(store: &'a ExternalStore) -> Self {
        Self {
            store,
            // The map stays usable after a panic: the worst case is one stale mark.
            in_use: CATALOGS.lock().unwrap_or_else(PoisonError::into_inner),
            dropped: Vec::new(),
        }
    }

    pub(crate) fn is_in_use(&self, name: &str) -> bool {
        let path = self.store.outbox().join(name);
        self.in_use.as_ref().is_some_and(|m| m.contains_key(&path))
    }

    /// Marks an outbox file as in use until the result drops. Release the catalog lock first:
    /// the drop takes it again.
    pub(crate) fn hold(&mut self, name: &str) -> InUse {
        let path = self.store.outbox().join(name);
        *self
            .in_use
            .get_or_insert_with(HashMap::new)
            .entry(path.clone())
            .or_default() += 1;
        InUse(path)
    }

    /// Deletes an outbox file after the changed catalog is saved.
    pub(crate) fn drop_file(&mut self, name: &str) {
        self.dropped.push(name.to_owned());
    }

    /// Reads the catalog and matches it with the outbox on disk.
    ///
    /// The outbox is local, so a file that the catalog does not know (a crash between the two
    /// writes, or a damaged catalog) is described and queued instead of lost.
    ///
    /// An I/O error is not an empty catalog: a save after it would replace the good file.
    pub(crate) fn try_load(&self) -> io::Result<Catalog> {
        let path = self.store.local_dir().join(CATALOG_FILE);
        let catalog = match fs::read(&path) {
            Ok(raw) => serde_json::from_slice::<Catalog>(&raw).unwrap_or_else(|_| {
                warn!("The backup catalog is unreadable and will be rebuilt");
                Catalog::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Catalog::default(),
            Err(e) => return Err(e),
        };
        Ok(self.match_outbox(catalog))
    }

    /// The catalog for a view or a decision that saves nothing. See [`Self::try_load`].
    pub(crate) fn load(&self) -> Catalog {
        self.try_load().unwrap_or_else(|_| {
            warn!("The backup catalog could not be read");
            self.match_outbox(Catalog::default())
        })
    }

    fn match_outbox(&self, mut catalog: Catalog) -> Catalog {
        catalog.schema_version = SCHEMA_VERSION;

        let outbox = FsSnapshotStore::new(self.store.outbox());
        let Ok(files) = outbox.list() else {
            return catalog;
        };
        catalog
            .entries
            .retain(|e| !e.pending || files.iter().any(|f| f.file_name == e.meta.file_name));
        for file in files {
            // A file in use without a record is one that `stage_snapshot` writes now.
            if catalog.find(&file.file_name).is_some() || self.is_in_use(&file.file_name) {
                continue;
            }
            let described = outbox
                .read(&file.file_name)
                .map(|p| store::describe_snapshot(&p))
                .unwrap_or_default();
            catalog.entries.push(Entry {
                meta: SnapshotMeta {
                    created_at: store::parse_snapshot_timestamp(&file.file_name)
                        .unwrap_or_else(Utc::now),
                    file_name: file.file_name,
                    trigger: SnapshotTrigger::Adopted,
                    byte_size: file.byte_size,
                    sqlite_change_counter: None,
                    db_schema_version: described.db_schema_version,
                    app_version: None,
                    entry_count: described.entry_count,
                    entry_date_range: described.entry_date_range,
                    auth_slot_types: described.auth_slot_types,
                    verified: false,
                },
                sha256: None,
                pending: true,
                damaged: false,
            });
        }
        catalog
    }

    pub(crate) fn save(&self, catalog: &Catalog) -> io::Result<()> {
        fs::create_dir_all(self.store.local_dir())?;
        let json = serde_json::to_vec_pretty(catalog)?;
        write_replace(self.store.local_dir(), CATALOG_FILE, &json, &RealIo)
    }

    /// Keeps only the newest automatic snapshot in the queue. A file that a copy reads stays.
    pub(crate) fn prune(&mut self, catalog: &mut Catalog) {
        let automatic = |e: &&Entry| {
            matches!(
                e.meta.trigger,
                SnapshotTrigger::Unlock | SnapshotTrigger::Lock
            )
        };
        let newest = catalog
            .pending()
            .filter(automatic)
            .max_by_key(|e| e.meta.created_at)
            .map(|e| e.meta.file_name.clone());
        let old: Vec<String> = catalog
            .pending()
            .filter(automatic)
            .map(|e| e.meta.file_name.clone())
            .filter(|name| Some(name) != newest.as_ref() && !self.is_in_use(name))
            .collect();
        for name in &old {
            catalog.remove(name);
            self.drop_file(name);
        }
    }
}

pub(crate) struct InUse(PathBuf);

impl Drop for InUse {
    fn drop(&mut self) {
        let mut marks = CATALOGS.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(marks) = marks.as_mut() else { return };
        if let Some(count) = marks.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                marks.remove(&self.0);
            }
        }
    }
}

/// Changes the catalog, unless the operation was cancelled while it ran.
pub(crate) fn update<T>(
    store: &ExternalStore,
    io: &dyn StoreIo,
    change: impl FnOnce(&mut Catalog, &mut CatalogGuard) -> T,
) -> Result<T, CopyStatus> {
    let mut guard = CatalogGuard::lock(store);
    if io.cancelled() {
        return Err(CopyStatus::Cancelled);
    }
    let mut catalog = guard.try_load()?;
    let result = change(&mut catalog, &mut guard);
    guard.save(&catalog).map_err(CopyStatus::from)?;
    let outbox = FsSnapshotStore::new(store.outbox());
    for name in &guard.dropped {
        if outbox.delete(name).is_err() {
            warn!("A backup could not be removed from the local queue");
        }
    }
    Ok(result)
}

pub(crate) fn read(store: &ExternalStore) -> Catalog {
    CatalogGuard::lock(store).load()
}

pub(crate) fn saved_canonical_dir(store: &ExternalStore) -> Option<PathBuf> {
    read(store).canonical_dir.map(PathBuf::from)
}

// ── Views for the app ─────────────────────────────────────────────────────────────────

/// One snapshot of an external store, for a list.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogSnapshot {
    #[serde(flatten)]
    pub meta: SnapshotMeta,
    /// Waits in the local queue for the backup folder.
    pub pending: bool,
    /// The file in the backup folder was changed or is damaged.
    pub damaged: bool,
}

/// The state of an external store, without its path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExternalOverview {
    /// `None` before the first contact with the folder.
    pub status: Option<CopyStatus>,
    pub last_copy_at: Option<DateTime<Utc>>,
    pub pending: usize,
}

/// Lists the snapshots of an external store, newest first, from local data only.
pub fn list_catalog(store: &ExternalStore) -> Vec<CatalogSnapshot> {
    let mut list: Vec<_> = read(store)
        .entries
        .into_iter()
        .map(|e| CatalogSnapshot {
            pending: e.pending,
            damaged: e.damaged,
            meta: e.meta,
        })
        .collect();
    list.sort_by(|a, b| {
        (b.meta.created_at, &b.meta.file_name).cmp(&(a.meta.created_at, &a.meta.file_name))
    });
    list
}

pub fn catalog_overview(store: &ExternalStore) -> ExternalOverview {
    let catalog = read(store);
    ExternalOverview {
        status: catalog.last_result.as_ref().map(|r| r.status),
        last_copy_at: catalog.last_copy_at,
        pending: catalog.pending().count(),
    }
}

/// How many backups wait for the folder.
pub fn pending_count(store: &ExternalStore) -> usize {
    read(store).pending().count()
}

/// How many backups are only on this device, for a decision to delete them. An error when the
/// local data cannot be read, because the answer must not be too low.
pub fn waiting_count(store: &ExternalStore) -> Result<usize, String> {
    let unreadable = "Cannot read the backup data";
    FsSnapshotStore::new(store.outbox())
        .list()
        .map_err(|_| unreadable)?;
    let guard = CatalogGuard::lock(store);
    let catalog = guard.try_load().map_err(|_| unreadable)?;
    Ok(catalog.pending().count())
}

/// The newest file that should be in the folder, for the file manager.
pub fn catalog_reveal_name(store: &ExternalStore) -> Option<String> {
    let catalog = read(store);
    let newest = catalog.published().max_by_key(|e| e.meta.created_at)?;
    Some(newest.meta.file_name.clone())
}

pub fn catalog_health(store: &ExternalStore, db_path: &Path) -> BackupHealth {
    let catalog = read(store);
    let accessible = !matches!(
        catalog.last_result.as_ref().map(|r| r.status),
        Some(CopyStatus::Unavailable | CopyStatus::NotOurStore | CopyStatus::Denied)
    );
    summarize_health(
        &catalog.metas(),
        &policy_for(db_path, StoreKind::User),
        catalog.last_failure,
        accessible,
    )
}

// ── Staging a snapshot ────────────────────────────────────────────────────────────────

/// Takes a user snapshot into the outbox, if the policy calls for one.
///
/// The same trigger, deduplication and interval rules as [`crate::backup::create_snapshot`],
/// applied to the catalog. Local I/O only, so the caller may hold the journal locks. The
/// caller serializes calls for one journal.
pub fn stage_snapshot(
    db: &DatabaseConnection,
    store: &ExternalStore,
    db_path: &Path,
    app_version: Option<&str>,
    trigger: SnapshotTrigger,
) -> Result<SnapshotOutcome, String> {
    if trigger.store() != Some(StoreKind::User) {
        return Err("Wrong backup store".into());
    }
    let outbox = store.outbox();
    let target = FsSnapshotStore::new(&outbox);
    let _ = target.sweep_temp_files();
    let catalog = read(store);
    let now = Utc::now();
    let decision = should_snapshot(
        &catalog.metas(),
        &trigger,
        store::read_change_counter(db_path),
        &policy_for(db_path, StoreKind::User),
        now,
    );
    if let SnapshotDecision::Skip(reason) = decision {
        return Ok(SnapshotOutcome::Skipped(reason));
    }
    let waiting = catalog
        .pending()
        .filter(|e| e.meta.trigger == SnapshotTrigger::Manual)
        .count();
    if trigger == SnapshotTrigger::Manual && waiting >= MAX_PENDING_MANUAL {
        return Err(ERR_OUTBOX_FULL.into());
    }

    let (name, _hold) = {
        let mut guard = CatalogGuard::lock(store);
        let name = store::snapshot_file_name_unless(Local::now(), |name| {
            catalog.find(name).is_some() || guard.is_in_use(name) || outbox.join(name).exists()
        });
        let hold = guard.hold(&name);
        (name, hold)
    };
    let ctx = BackupContext::base(db_path, &outbox, app_version);
    let result = write_snapshot(db, &ctx, &target, trigger.clone(), name);

    let saved = update(store, &RealIo, |catalog, guard| match &result {
        Ok(meta) => {
            catalog.last_failure = None;
            catalog.entries.push(Entry {
                meta: meta.clone(),
                sha256: None,
                pending: true,
                damaged: false,
            });
            guard.prune(catalog);
        }
        Err(_) => catalog.last_failure = Some(BackupFailure { at: now, trigger }),
    });
    if saved.is_err() {
        // The next load finds the file in the outbox, so the snapshot itself is safe.
        warn!("The backup catalog could not be saved");
    }
    result.map(|meta| SnapshotOutcome::Created(Box::new(meta)))
}

// ── External manifest ─────────────────────────────────────────────────────────────────

/// One file in the external manifest. Everybody with access to the folder can read this, so
/// it has no field for counts, date ranges, sign-in types or versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExternalFile {
    pub file_name: String,
    pub created_at: DateTime<Utc>,
    pub trigger: SnapshotTrigger,
    pub byte_size: u64,
    pub sha256: String,
}

impl ExternalFile {
    pub(crate) fn from_entry(entry: &Entry) -> Option<Self> {
        Some(Self {
            file_name: entry.meta.file_name.clone(),
            created_at: entry.meta.created_at,
            trigger: entry.meta.trigger.clone(),
            byte_size: entry.meta.byte_size,
            sha256: entry.sha256.clone()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExternalManifest {
    pub schema_version: u32,
    pub journal_id: String,
    pub snapshots: Vec<ExternalFile>,
}

impl ExternalManifest {
    pub(crate) fn empty(journal_id: &str) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            journal_id: journal_id.to_owned(),
            snapshots: Vec::new(),
        }
    }

    pub(crate) fn find(&self, name: &str) -> Option<&ExternalFile> {
        self.snapshots.iter().find(|f| f.file_name == name)
    }
}

pub(crate) enum ManifestState {
    Missing,
    Damaged,
    Readable(ExternalManifest),
}

pub(crate) fn read_manifest(dir: &Path) -> io::Result<ManifestState> {
    let path = dir.join(MANIFEST_FILE);
    match is_plain_file(&path) {
        Ok(true) => {}
        Ok(false) => return Ok(ManifestState::Damaged),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ManifestState::Missing),
        Err(e) => return Err(e),
    }
    let mut raw = Vec::new();
    fs::File::open(&path)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_MANIFEST_BYTES {
        return Ok(ManifestState::Damaged);
    }
    Ok(match serde_json::from_slice::<ExternalManifest>(&raw) {
        Ok(mut manifest) => {
            manifest
                .snapshots
                .retain(|f| is_owned_snapshot(&f.file_name));
            ManifestState::Readable(manifest)
        }
        Err(_) => ManifestState::Damaged,
    })
}

/// One lock for each store folder, so that two operations of this process do not lose each
/// other's manifest records. Held during I/O on the folder: never take it with a journal lock
/// or the catalog lock.
fn manifest_lock(dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    locks
        .get_or_insert_with(HashMap::new)
        .entry(dir.to_owned())
        .or_default()
        .clone()
}

/// Writes `known` into the manifest of the store in `dir`.
///
/// A record that `known` does not have stays when its file exists: another device can use the
/// same store. A record without a file goes away.
pub(crate) fn write_manifest(
    dir: &Path,
    journal_id: &str,
    known: impl FnOnce() -> Vec<ExternalFile>,
    io: &dyn StoreIo,
) -> Result<(), CopyStatus> {
    let lock = manifest_lock(dir);
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    step(io, Step::Manifest)?;
    let old = match read_manifest(dir)? {
        ManifestState::Readable(m) if m.journal_id == journal_id => m,
        _ => return Err(CopyStatus::NotOurStore),
    };
    // Read under the lock, so the last writer always writes the newest catalog.
    let known = known();
    let mut manifest = ExternalManifest::empty(journal_id);
    for file in old.snapshots {
        if known.iter().all(|k| k.file_name != file.file_name)
            && is_plain_file(&dir.join(&file.file_name)).unwrap_or(false)
        {
            manifest.snapshots.push(file);
        }
    }
    manifest.snapshots.extend(known);
    save_manifest(dir, &mut manifest, io)
}

pub(crate) fn save_manifest(
    dir: &Path,
    manifest: &mut ExternalManifest,
    io: &dyn StoreIo,
) -> Result<(), CopyStatus> {
    manifest
        .snapshots
        .sort_by(|a, b| (b.created_at, &b.file_name).cmp(&(a.created_at, &a.file_name)));
    let json = serde_json::to_vec_pretty(manifest).map_err(io::Error::from)?;
    Ok(write_replace(dir, MANIFEST_FILE, &json, io)?)
}

/// Manifest records of everything the catalog has in the folder.
pub(crate) fn published_files(store: &ExternalStore) -> Vec<ExternalFile> {
    read(store)
        .published()
        .filter_map(ExternalFile::from_entry)
        .collect()
}
