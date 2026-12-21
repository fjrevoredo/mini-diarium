//! Copying to the selected folder, reconciliation, retention and deletion.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, Utc};

use super::catalog::{
    self, published_files, read_manifest, update, write_manifest, CatalogGuard, Entry,
    ExternalFile, ExternalManifest, LastResult, ManifestState,
};
use super::io::{
    copy_verified, fingerprint, is_owned_snapshot, is_owned_temp, is_plain_dir, is_plain_file,
    rename_new, step, temp_name, CopyStatus, Fingerprint, Step, StoreIo, TempGuard,
};
use super::ExternalStore;
use crate::backup::policy::{plan_retention, SnapshotMeta, SnapshotTrigger};
use crate::backup::{policy_for, store as names, StoreKind};

/// A temporary file of another device can still be in use, so only an old one is removed.
pub(crate) const TEMP_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_NAME_ATTEMPTS: usize = 20;

pub(crate) const ERR_NOT_FOUND: &str = "Snapshot not found";
const ERR_IN_USE: &str = "This backup is being copied now. Try again later";

/// Proves that the store exists and belongs to the journal.
///
/// An unmounted drive can leave an empty folder on the local disk, so a missing store or
/// manifest is a state to report and never a reason to create one.
pub(crate) fn check_store(
    store: &ExternalStore,
    io: &dyn StoreIo,
) -> Result<ExternalManifest, CopyStatus> {
    step(io, Step::Check)?;
    let dir = store.dir();
    if !is_plain_dir(&dir)? {
        return Err(CopyStatus::NotOurStore);
    }
    match read_manifest(&dir)? {
        ManifestState::Readable(m) if m.journal_id == store.journal_id() => Ok(m),
        _ => Err(CopyStatus::NotOurStore),
    }
}

/// Whether the store is there and belongs to the journal. Slow: call it without journal locks.
pub fn store_answers(store: &ExternalStore, io: &dyn StoreIo) -> bool {
    check_store(store, io).is_ok()
}

/// The owned snapshot files in a store folder, with their sizes. Links are not files.
pub(crate) fn list_files(dir: &Path, io: &dyn StoreIo) -> Result<HashMap<String, u64>, CopyStatus> {
    step(io, Step::Check)?;
    let mut files = HashMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !is_owned_snapshot(&name) {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_file() && !meta.file_type().is_symlink() {
            files.insert(name, meta.len());
        }
    }
    Ok(files)
}

pub(crate) fn sweep_temps(dir: &Path, now: SystemTime) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some(now.duration_since(modified).ok()? > TEMP_MAX_AGE)
        };
        let owned = entry.file_name().to_str().is_some_and(is_owned_temp);
        if owned && is_plain_file(&entry.path()).unwrap_or(false) && old() == Some(true) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// ── One file ──────────────────────────────────────────────────────────────────────────

/// Where [`place`] puts a file.
pub(crate) struct Target<'a> {
    pub dir: &'a Path,
    /// The folder is an external store, so a link in its place is refused.
    pub external: bool,
    /// Names that are not free although no file has them.
    pub taken: &'a dyn Fn(&str) -> bool,
}

pub(crate) struct Placed {
    pub file_name: String,
    pub print: Fingerprint,
    /// `false` when the same file was already there.
    pub created: bool,
}

/// Copies `source` into the target folder under `name`, or under a free name when another
/// file has it. A file with the same content counts as copied.
pub(crate) fn place(
    source: &Path,
    name: &str,
    created_at: DateTime<Utc>,
    expected: Option<&str>,
    target: &Target,
    io: &dyn StoreIo,
) -> Result<Placed, CopyStatus> {
    let check_dir = || -> Result<(), CopyStatus> {
        if target.external && !is_plain_dir(target.dir)? {
            return Err(CopyStatus::NotOurStore);
        }
        Ok(())
    };
    let expect = |print: &Fingerprint| {
        if expected.is_some_and(|hash| hash != print.sha256) {
            return Err(CopyStatus::Corrupt);
        }
        Ok(())
    };
    check_dir()?;
    let wanted = target.dir.join(name);
    if is_plain_file(&wanted).unwrap_or(false)
        && fs::metadata(&wanted)?.len() == fs::metadata(source)?.len()
    {
        let print = fingerprint(source, io)?;
        expect(&print)?;
        if fingerprint(&wanted, io)? == print {
            return Ok(Placed {
                file_name: name.to_owned(),
                print,
                created: false,
            });
        }
    }

    let temp = target.dir.join(temp_name());
    let print = copy_verified(source, &temp, io)?;
    let guard = TempGuard::new(temp.clone());
    expect(&print)?;
    let mut file_name = name.to_owned();
    for _ in 0..MAX_NAME_ATTEMPTS {
        let path = target.dir.join(&file_name);
        if file_name == name || !(target.taken)(&file_name) {
            step(io, Step::Rename)?;
            check_dir()?;
            match rename_new(&temp, &path) {
                Ok(()) => {
                    guard.keep();
                    return Ok(Placed {
                        file_name,
                        print,
                        created: true,
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        let refused = file_name;
        file_name = names::snapshot_file_name_unless(created_at.with_timezone(&Local), |n| {
            n == refused || (target.taken)(n) || target.dir.join(n).exists()
        });
    }
    Err(CopyStatus::Unavailable)
}

/// Deletes one snapshot of the store. The caller has checked the store. The link checks run
/// again here, directly before the delete.
pub(crate) fn remove_file(dir: &Path, name: &str, io: &dyn StoreIo) -> Result<(), CopyStatus> {
    step(io, Step::Delete)?;
    let path = dir.join(name);
    if !is_owned_snapshot(name) || !is_plain_dir(dir)? {
        return Err(CopyStatus::NotOurStore);
    }
    match is_plain_file(&path) {
        Ok(true) => match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
        Ok(false) => Err(CopyStatus::NotOurStore),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

// ── The worker run ────────────────────────────────────────────────────────────────────

/// Copies every waiting snapshot, reconciles the catalog with the folder and applies the
/// retention policy. Saves the result in the catalog, unless the operation was cancelled.
///
/// `retention` is false when the automatic backups of the journal are off.
pub fn publish_pending(
    store: &ExternalStore,
    db_path: &Path,
    retention: bool,
    io: &dyn StoreIo,
) -> CopyStatus {
    record(store, io, publish_all(store, db_path, retention, io))
}

/// Matches the catalog with the files in the folder, without a copy.
pub(crate) fn reconcile(store: &ExternalStore, io: &dyn StoreIo) -> CopyStatus {
    record(store, io, reconcile_files(store, io))
}

fn record(store: &ExternalStore, io: &dyn StoreIo, result: Result<(), CopyStatus>) -> CopyStatus {
    let status = result.err().unwrap_or(CopyStatus::Published);
    if status == CopyStatus::Cancelled {
        return status;
    }
    match update(store, io, |catalog, _| {
        catalog.last_result = Some(LastResult {
            at: Utc::now(),
            status,
        });
    }) {
        Err(CopyStatus::Cancelled) => CopyStatus::Cancelled,
        _ => status,
    }
}

fn publish_all(
    store: &ExternalStore,
    db_path: &Path,
    retention: bool,
    io: &dyn StoreIo,
) -> Result<(), CopyStatus> {
    check_store(store, io)?;
    sweep_temps(&store.dir(), SystemTime::now());
    let mut waiting: Vec<_> = catalog::read(store)
        .pending()
        .filter(|e| !e.damaged)
        .map(|e| (e.meta.created_at, e.meta.file_name.clone()))
        .collect();
    waiting.sort();
    let mut copied = false;
    for (_, name) in waiting {
        copied |= publish_one(store, &name, io)?;
    }
    reconcile_files(store, io)?;
    if copied && retention {
        retain(store, db_path, io)?;
    }
    Ok(())
}

/// Copies one waiting snapshot. `false` when it is gone or its local file is damaged.
fn publish_one(store: &ExternalStore, name: &str, io: &dyn StoreIo) -> Result<bool, CopyStatus> {
    let outbox = store.outbox();
    let (entry, known, _hold) = {
        let mut guard = CatalogGuard::lock(store);
        let catalog = guard.load();
        let Some(entry) = catalog.find(name).filter(|e| e.pending).cloned() else {
            return Ok(false);
        };
        let hold = guard.hold(name);
        (entry, catalog, hold)
    };
    let source = outbox.join(name);
    if names::file_size(&source) != Some(entry.meta.byte_size) {
        update(store, io, |catalog, _| {
            if let Some(entry) = catalog.find_mut(name) {
                entry.damaged = true;
            }
        })?;
        return Ok(false);
    }

    let dir = store.dir();
    let placed = place(
        &source,
        name,
        entry.meta.created_at,
        None,
        &Target {
            dir: &dir,
            external: true,
            taken: &|n| known.find(n).is_some() || outbox.join(n).exists(),
        },
        io,
    )?;

    let mut published = Entry {
        sha256: Some(placed.print.sha256),
        pending: false,
        ..entry
    };
    published.meta.file_name = placed.file_name;
    // The manifest comes before the catalog. After a crash in between, the file is still in
    // the outbox, and the next run finds the same content in the folder.
    write_manifest(
        &dir,
        store.journal_id(),
        || {
            let mut files = published_files(store);
            files.retain(|f| f.file_name != published.meta.file_name);
            files.extend(ExternalFile::from_entry(&published));
            files
        },
        io,
    )?;
    update(store, io, |catalog, guard| {
        // A verification can have changed the record during the copy.
        if let Some(now) = catalog.find(name) {
            published.meta.verified = now.meta.verified;
        }
        catalog.remove(name);
        catalog.remove(&published.meta.file_name);
        catalog.entries.push(published);
        catalog.last_copy_at = Some(Utc::now());
        guard.drop_file(name);
    })?;
    Ok(true)
}

fn reconcile_files(store: &ExternalStore, io: &dyn StoreIo) -> Result<(), CopyStatus> {
    let before: Vec<String> = catalog::read(store)
        .published()
        .map(|e| e.meta.file_name.clone())
        .collect();
    let manifest = check_store(store, io)?;
    let files = list_files(&store.dir(), io)?;
    update(store, io, |catalog, _| {
        // Only a file that was in the folder before the listing can be missing now: a copy
        // that ends during the listing is not in it.
        catalog.entries.retain(|e| {
            e.pending
                || files.contains_key(&e.meta.file_name)
                || !before.contains(&e.meta.file_name)
        });
        for (name, size) in &files {
            let listed = manifest.find(name);
            if let Some(entry) = catalog.find_mut(name) {
                if entry.pending {
                    continue;
                }
                let other_hash = listed
                    .zip(entry.sha256.as_ref())
                    .is_some_and(|(file, hash)| file.sha256 != *hash);
                if *size != entry.meta.byte_size || other_hash {
                    entry.damaged = true;
                    entry.meta.verified = false;
                }
                if entry.sha256.is_none() {
                    entry.sha256 = listed.map(|f| f.sha256.clone());
                }
            } else if !before.contains(name) {
                catalog.entries.push(adopt(name, *size, listed));
            }
        }
    })
}

/// A record for a file of another device. Its content is unknown until the user verifies it:
/// SQLite never opens a file in the folder.
fn adopt(name: &str, size: u64, listed: Option<&ExternalFile>) -> Entry {
    Entry {
        meta: SnapshotMeta {
            file_name: name.to_owned(),
            created_at: listed
                .map(|f| f.created_at)
                .or_else(|| names::parse_snapshot_timestamp(name))
                .unwrap_or_else(Utc::now),
            trigger: listed
                .map(|f| f.trigger.clone())
                .filter(|t| t.store() == Some(StoreKind::User))
                .unwrap_or(SnapshotTrigger::Adopted),
            byte_size: size,
            sqlite_change_counter: None,
            db_schema_version: None,
            app_version: None,
            entry_count: None,
            entry_date_range: None,
            auth_slot_types: Vec::new(),
            verified: false,
        },
        sha256: listed.map(|f| f.sha256.clone()),
        pending: false,
        damaged: listed.is_some_and(|f| f.byte_size != size),
    }
}

fn retain(store: &ExternalStore, db_path: &Path, io: &dyn StoreIo) -> Result<(), CopyStatus> {
    let metas: Vec<SnapshotMeta> = catalog::read(store)
        .published()
        .filter(|e| !e.damaged)
        .map(|e| e.meta.clone())
        .collect();
    let policy = policy_for(db_path, StoreKind::User);
    let evict = plan_retention(&metas, &policy, Utc::now()).evict;
    if evict.is_empty() {
        return Ok(());
    }
    let dir = store.dir();
    for old in &evict {
        remove_file(&dir, &old.file_name, io)?;
        update(store, io, |catalog, _| catalog.remove(&old.file_name))?;
    }
    write_manifest(&dir, store.journal_id(), || published_files(store), io)
}

// ── Deletion by the user ──────────────────────────────────────────────────────────────

/// Deletes one snapshot, waiting or copied.
pub fn delete_external(store: &ExternalStore, name: &str, io: &dyn StoreIo) -> Result<(), String> {
    let entry = catalog::read(store)
        .find(name)
        .cloned()
        .ok_or(ERR_NOT_FOUND)?;
    if entry.pending {
        return update(store, io, |catalog, guard| {
            if guard.is_in_use(name) {
                return Err(ERR_IN_USE.to_string());
            }
            if catalog.find(name).is_some_and(|e| e.pending) {
                catalog.remove(name);
                guard.drop_file(name);
            }
            Ok(())
        })
        .map_err(String::from)?;
    }
    check_store(store, io)?;
    remove_file(&store.dir(), name, io)?;
    update(store, io, |catalog, _| catalog.remove(name))?;
    // The file is gone. A manifest that still names it is corrected by the next write.
    let _ = write_manifest(
        &store.dir(),
        store.journal_id(),
        || published_files(store),
        io,
    );
    Ok(())
}

/// What [`clear_external`] removed.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ExternalDeleteSummary {
    pub deleted: usize,
    pub failed: usize,
    /// The folder did not answer, so its files stay. The local queue is empty anyway.
    pub folder_unavailable: bool,
}

/// Deletes the local queue and every snapshot in the store. The store and its manifest stay,
/// so the next backup finds a store that belongs to the journal.
pub fn clear_external(
    store: &ExternalStore,
    io: &dyn StoreIo,
) -> Result<ExternalDeleteSummary, String> {
    let mut summary = ExternalDeleteSummary::default();
    update(store, io, |catalog, guard| {
        let names: Vec<_> = catalog
            .pending()
            .map(|e| e.meta.file_name.clone())
            .collect();
        for name in names {
            if guard.is_in_use(&name) {
                summary.failed += 1;
            } else {
                catalog.remove(&name);
                guard.drop_file(&name);
                summary.deleted += 1;
            }
        }
    })?;

    let dir = store.dir();
    let files = match check_store(store, io).and_then(|_| list_files(&dir, io)) {
        Ok(files) => files,
        Err(CopyStatus::Cancelled) => return Err(CopyStatus::Cancelled.into()),
        Err(_) => {
            summary.failed += catalog::read(store).published().count();
            summary.folder_unavailable = true;
            return Ok(summary);
        }
    };
    for name in files.keys() {
        match remove_file(&dir, name, io) {
            Ok(()) => summary.deleted += 1,
            Err(CopyStatus::Cancelled) => return Err(CopyStatus::Cancelled.into()),
            Err(_) => summary.failed += 1,
        }
    }
    let _ = reconcile(store, io);
    let _ = write_manifest(&dir, store.journal_id(), || published_files(store), io);
    Ok(summary)
}

/// Removes the catalog and the outbox of a journal that no longer uses the store.
pub fn forget_local(store: &ExternalStore) {
    let _guard = CatalogGuard::lock(store);
    if fs::remove_dir_all(store.local_dir()).is_err() && store.local_dir().exists() {
        log::warn!("The local data of a backup folder could not be removed");
    }
}

/// Removes catalogs and outboxes without a registered journal. Keeps those with a waiting
/// backup, because only the user may decide to delete it. Refuses a damaged configuration,
/// because every journal then looks unregistered.
pub fn clean_unregistered(app: &Path) -> Result<(), String> {
    let live: Vec<String> = crate::config::strict_journals(app)?
        .into_iter()
        .map(|j| j.id)
        .collect();
    if live.is_empty() {
        return Ok(());
    }
    let root = app.join(super::LOCAL_DIR);
    if !is_plain_dir(&root).unwrap_or(false) {
        return Ok(());
    }
    for entry in fs::read_dir(&root)
        .map_err(|_| "Cannot read the backup data")?
        .flatten()
    {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if live.iter().any(|id| id.eq_ignore_ascii_case(&name)) {
            continue;
        }
        // `selected` has no meaning for a store that is only removed.
        if let Ok(store) = ExternalStore::new(app, &name, app) {
            if !is_plain_dir(store.local_dir()).unwrap_or(false) {
                continue;
            }
            if super::waiting_count(&store) == Ok(0) {
                forget_local(&store);
            } else {
                log::warn!("Kept the waiting backups of a journal that is not in the list");
            }
        }
    }
    Ok(())
}
