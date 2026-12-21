//! Local copies of a backup, for every operation that opens it with SQLite.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::catalog::{update, CatalogGuard};
use super::io::{copy_verified, is_owned_snapshot, is_plain_dir, CopyStatus, StoreIo};
use super::publish::{check_store, ERR_NOT_FOUND, TEMP_MAX_AGE};
use super::ExternalStore;
use crate::backup::policy::SnapshotMeta;
use crate::backup::store;
use crate::db::DatabaseConnection;

pub(crate) const STAGING_DIR: &str = "staging";

pub const ERR_CHANGED: &str = "This backup was changed outside the app or is damaged";
const ERR_NO_SPACE: &str = "The backup could not be copied to this device";

/// A private folder in app data with one encrypted copy. Both go away on drop, so drop every
/// SQLite connection to the copy first.
#[derive(Debug)]
pub struct StagedSnapshot {
    dir: PathBuf,
    file_name: String,
    pub(crate) sha256: String,
}

impl StagedSnapshot {
    /// The folder, in the shape [`crate::backup::restore_from_snapshot`] expects.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(&self.file_name)
    }

    /// Copies `source` into a new folder below `root`.
    pub(crate) fn copy(
        root: &Path,
        source: &Path,
        file_name: &str,
        io: &dyn StoreIo,
    ) -> std::io::Result<Self> {
        let mut staged = Self {
            dir: root.join(super::io::random_hex()),
            file_name: file_name.to_owned(),
            sha256: String::new(),
        };
        fs::create_dir_all(&staged.dir)?;
        staged.sha256 = copy_verified(source, &staged.path(), io)?.sha256;
        Ok(staged)
    }
}

impl Drop for StagedSnapshot {
    fn drop(&mut self) {
        if fs::remove_dir_all(&self.dir).is_err() && self.dir.exists() {
            log::warn!("A temporary copy of a backup could not be removed");
        }
    }
}

/// Copies a backup of the store to this device and compares it with the known SHA-256.
///
/// A waiting backup comes from the outbox. Slow: call it without journal locks.
pub fn stage_for_read(
    store: &ExternalStore,
    file_name: &str,
    io: &dyn StoreIo,
) -> Result<StagedSnapshot, String> {
    if !is_owned_snapshot(file_name) {
        return Err(ERR_NOT_FOUND.into());
    }
    let (entry, _hold) = {
        let mut guard = CatalogGuard::lock(store);
        let entry = guard.load().find(file_name).cloned().ok_or(ERR_NOT_FOUND)?;
        let hold = entry.pending.then(|| guard.hold(file_name));
        (entry, hold)
    };
    let source = if entry.pending {
        store.outbox()
    } else {
        check_store(store, io)?;
        store.dir()
    }
    .join(file_name);
    if !super::io::is_plain_file(&source).map_err(CopyStatus::from)? {
        return Err(ERR_NOT_FOUND.into());
    }

    let staged = StagedSnapshot::copy(&store.staging(), &source, file_name, io).map_err(|e| {
        match CopyStatus::from(e) {
            // The full disk is the one of this device.
            CopyStatus::Full => ERR_NO_SPACE.to_string(),
            status => status.into(),
        }
    })?;
    if entry.sha256.as_ref().is_some_and(|h| *h != staged.sha256) {
        update(store, io, |catalog, _| {
            if let Some(entry) = catalog.find_mut(file_name) {
                entry.damaged = true;
                entry.meta.verified = false;
            }
        })?;
        return Err(ERR_CHANGED.into());
    }
    Ok(staged)
}

/// Checks a staged copy against the live master key and records the result.
///
/// Also fills the details of a backup that another device made. Local I/O only.
pub fn verify_staged(
    db: &DatabaseConnection,
    store: &ExternalStore,
    staged: &StagedSnapshot,
    io: &dyn StoreIo,
) -> Result<SnapshotMeta, String> {
    let verified = store::verify_snapshot(&staged.path(), db.key()).is_ok();
    if !verified {
        log::warn!("Snapshot verification failed");
    }
    record_details(store, staged, Some(verified), io)
}

/// Saves what the local copy shows without a key: the counts, the date range, the sign-in
/// types, and the SHA-256 when the catalog has none.
pub fn record_details(
    store: &ExternalStore,
    staged: &StagedSnapshot,
    verified: Option<bool>,
    io: &dyn StoreIo,
) -> Result<SnapshotMeta, String> {
    let described = store::describe_snapshot(&staged.path());
    update(store, io, |catalog, _| {
        let entry = catalog.find_mut(&staged.file_name)?;
        entry.sha256.get_or_insert_with(|| staged.sha256.clone());
        let meta = &mut entry.meta;
        meta.db_schema_version = described.db_schema_version;
        meta.entry_count = described.entry_count;
        meta.entry_date_range = described.entry_date_range;
        meta.auth_slot_types = described.auth_slot_types;
        meta.byte_size = store::file_size(&staged.path()).unwrap_or(meta.byte_size);
        if let Some(verified) = verified {
            meta.verified = verified;
            // A backup that this key cannot read stays marked: only a good copy clears it.
            entry.damaged &= !verified;
        }
        Some(entry.meta.clone())
    })?
    .ok_or_else(|| ERR_NOT_FOUND.into())
}

/// Removes staged copies that a crash left behind. A younger folder can belong to another
/// running instance of the app.
pub fn clean_staging(app: &Path, now: SystemTime) {
    let root = app.join(STAGING_DIR);
    if !is_plain_dir(&root).unwrap_or(false) {
        return;
    }
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .is_some_and(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()));
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > TEMP_MAX_AGE));
        if ours && old && is_plain_dir(&entry.path()).unwrap_or(false) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
