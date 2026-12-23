//! Validation of a selected folder and creation of the store in it.
//!
//! This is the only place that creates a store folder.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;

use super::catalog::{
    read_manifest, save_manifest, saved_canonical_dir, ExternalFile, ExternalManifest,
    ManifestState,
};
use super::io::{
    fingerprint, is_plain_dir, is_plain_file, rename_new, step, temp_name, CopyStatus, Step,
    StoreIo, TempGuard,
};
use super::publish::list_files;
use super::{within, without_verbatim, ExternalStore, STORE_PREFIX};
use crate::backup::{store as names, SnapshotTrigger, MANIFEST_FILE};
use crate::config::{external_store, is_portal_path, registered_paths, JournalConfig};

pub const ERR_NOT_ABSOLUTE: &str = "Path must be absolute";
pub const ERR_NOT_A_FOLDER: &str = "The backup folder does not exist";
pub const ERR_PORTAL_FOLDER: &str = "This folder is available only for a short time";
pub const ERR_RESERVED_FOLDER: &str = "This folder already holds data of the app";
pub const ERR_LINKED_STORE: &str = "The backup folder contains a link in place of the backups";
pub const ERR_OTHER_JOURNAL: &str = "The backup folder holds the backups of another journal";
/// The store has files, but its manifest is missing or damaged. The app asks the user and then
/// calls [`prepare_store`] with `rebuild`.
pub const ERR_STORE_NEEDS_REPAIR: &str = "The list of backups in this folder is damaged";

/// A property of a folder that is allowed, but that the user must know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderWarning {
    /// The journal has no password or key file, so a backup opens only on this device.
    LocalOnly,
    /// Windows can keep a private copy of AppData for a Store app, and an uninstall deletes it.
    AppData,
}

/// Refuses a folder that cannot hold backups, before anything changes.
pub fn validate_folder(
    app: &Path,
    journals: &[JournalConfig],
    journal_id: &str,
    chosen: &Path,
) -> Result<Vec<FolderWarning>, String> {
    if !chosen.is_absolute() {
        return Err(ERR_NOT_ABSOLUTE.into());
    }
    if !chosen.is_dir() {
        return Err(ERR_NOT_A_FOLDER.into());
    }
    // A link, a junction or a mapped drive must not hide an overlap.
    let canonical = chosen.canonicalize().map_err(|_| ERR_NOT_A_FOLDER)?;
    let canonical = without_verbatim(&canonical);
    let selected = without_verbatim(chosen);
    let forms = [&selected, &canonical];
    if forms.iter().any(|p| is_portal_path(&p.to_string_lossy())) {
        return Err(ERR_PORTAL_FOLDER.into());
    }

    let mut reserved = both_forms(app);
    for journal in journals {
        if let Ok((_, default_store)) = registered_paths(journal) {
            // `backups/`, the parent that all default stores in this folder share.
            reserved.extend(default_store.parent().map(both_forms).unwrap_or_default());
        }
        if let Some(store) = external_store(app, journal) {
            reserved.extend(saved_canonical_dir(&store).map(|p| without_verbatim(&p)));
        }
    }
    let in_a_store = |p: &Path| {
        p.components().any(|c| {
            let name = c.as_os_str().to_string_lossy().to_lowercase();
            name.strip_prefix(STORE_PREFIX)
                .is_some_and(|id| journals.iter().any(|j| j.id.eq_ignore_ascii_case(id)))
        })
    };
    for form in forms {
        if reserved.iter().any(|root| within(form, root)) || in_a_store(form) {
            return Err(ERR_RESERVED_FOLDER.into());
        }
    }

    let mut warnings = Vec::new();
    if journals
        .iter()
        .any(|j| j.id == journal_id && j.auto_key.is_some())
    {
        warnings.push(FolderWarning::LocalOnly);
    }
    if in_windows_app_data(&canonical) {
        warnings.push(FolderWarning::AppData);
    }
    Ok(warnings)
}

fn both_forms(path: &Path) -> Vec<PathBuf> {
    let resolved = path.canonicalize().ok().map(|p| without_verbatim(&p));
    let mut forms = vec![without_verbatim(path)];
    forms.extend(resolved);
    forms
}

fn in_windows_app_data(path: &Path) -> bool {
    cfg!(windows)
        && ["LOCALAPPDATA", "APPDATA"].iter().any(|name| {
            std::env::var_os(name).is_some_and(|root| {
                both_forms(Path::new(&root))
                    .iter()
                    .any(|root| within(path, root))
            })
        })
}

/// A store that is ready for use.
pub struct PreparedStore {
    /// This call created the folder, so a cancelled change can remove it.
    pub created: bool,
    pub(crate) canonical: PathBuf,
}

/// Creates the store folder, or accepts the one that this journal already has there.
///
/// Also proves that the folder allows a write, a flush, a rename and a delete, because the
/// engine needs all four for every backup.
pub fn prepare_store(
    store: &ExternalStore,
    rebuild: bool,
    io: &dyn StoreIo,
) -> Result<PreparedStore, String> {
    step(io, Step::Check).map_err(CopyStatus::from)?;
    if !store.selected().is_dir() {
        return Err(ERR_NOT_A_FOLDER.into());
    }
    let dir = store.dir();
    let created = match is_plain_dir(&dir) {
        Ok(true) => false,
        Ok(false) => return Err(ERR_LINKED_STORE.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&dir).map_err(CopyStatus::from)?;
            true
        }
        Err(e) => return Err(CopyStatus::from(e).into()),
    };
    let result = (|| -> Result<PathBuf, String> {
        probe(&dir, io).map_err(CopyStatus::from)?;
        accept_manifest(store, &dir, rebuild, io)?;
        Ok(dir.canonicalize().map_err(CopyStatus::from)?)
    })();
    match result {
        Ok(canonical) => Ok(PreparedStore { created, canonical }),
        Err(e) => {
            if created {
                remove_empty_store(store);
            }
            Err(e)
        }
    }
}

fn accept_manifest(
    store: &ExternalStore,
    dir: &Path,
    rebuild: bool,
    io: &dyn StoreIo,
) -> Result<(), String> {
    let state = read_manifest(dir).map_err(CopyStatus::from)?;
    let missing = matches!(state, ManifestState::Missing);
    if let ManifestState::Readable(manifest) = state {
        return if manifest.journal_id == store.journal_id() {
            Ok(())
        } else {
            Err(ERR_OTHER_JOURNAL.into())
        };
    }
    let files = list_files(dir, io)?;
    // No manifest and no snapshots: a setup that stopped halfway. Nothing can be lost.
    let stopped_halfway = missing && files.is_empty();
    if !rebuild && !stopped_halfway {
        return Err(ERR_STORE_NEEDS_REPAIR.into());
    }
    if !missing && !is_plain_file(&dir.join(MANIFEST_FILE)).unwrap_or(false) {
        return Err(ERR_LINKED_STORE.into());
    }
    let mut manifest = ExternalManifest::empty(store.journal_id());
    for (file_name, byte_size) in files {
        let print = fingerprint(&dir.join(&file_name), io).map_err(CopyStatus::from)?;
        manifest.snapshots.push(ExternalFile {
            created_at: names::parse_snapshot_timestamp(&file_name).unwrap_or_else(Utc::now),
            trigger: SnapshotTrigger::Adopted,
            byte_size,
            sha256: print.sha256,
            file_name,
        });
    }
    save_manifest(dir, &mut manifest, io).map_err(String::from)
}

fn probe(dir: &Path, io: &dyn StoreIo) -> std::io::Result<()> {
    let (first, second) = (dir.join(temp_name()), dir.join(temp_name()));
    step(io, Step::Copy)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&first)?;
    let first_guard = TempGuard::new(first.clone());
    file.write_all(b"fenmark")?;
    super::io::flush(&file)?;
    drop(file);
    step(io, Step::Rename)?;
    rename_new(&first, &second)?;
    first_guard.keep();
    step(io, Step::Delete)?;
    fs::remove_file(&second)
}

/// The file that macOS makes for the attributes of the manifest on drives without support for
/// them, for example exFAT.
const MANIFEST_SIDECAR: &str = "._manifest.json";

/// Removes a store that a cancelled change created. A folder with any other file stays.
pub(crate) fn remove_empty_store(store: &ExternalStore) {
    let dir = store.dir();
    if !is_plain_dir(&dir).unwrap_or(false) {
        return;
    }
    let only_manifest = fs::read_dir(&dir).is_ok_and(|entries| {
        entries.flatten().all(|e| {
            matches!(
                e.file_name().to_str(),
                Some(MANIFEST_FILE | MANIFEST_SIDECAR)
            )
        })
    });
    if only_manifest {
        // macOS deletes the second file together with the first one. Other systems do not.
        let _ = fs::remove_file(dir.join(MANIFEST_FILE));
        let _ = fs::remove_file(dir.join(MANIFEST_SIDECAR));
        let _ = fs::remove_dir(&dir);
    }
}
