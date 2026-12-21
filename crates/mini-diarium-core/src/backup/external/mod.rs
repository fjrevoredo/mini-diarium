//! User backups in a folder that the user selected (a network drive, a mounted share, a
//! cloud-synced folder).
//!
//! The folder can be slow, can disappear, and can hold other files of the user. Three rules
//! follow, and every function here keeps them:
//!
//! 1. A decision never needs the folder. Snapshots go to a local *outbox* first, and the local
//!    *catalog* answers every list, dedup and interval question.
//! 2. SQLite never opens a file in the folder. Bytes are copied, compared and hashed; SQLite
//!    opens only local copies ([`staged`]).
//! 3. Only files with a name this engine generates are deleted, and a missing store is never
//!    created again outside [`setup`]: an unmounted drive leaves an empty folder behind.
//!
//! | File | Responsibility |
//! |---|---|
//! | [`io`] | File primitives, the test/progress seam, and error categories. |
//! | [`setup`] | Folder validation and creation of the store. |
//! | [`catalog`] | The local catalog, the outbox and the reduced external manifest. |
//! | [`publish`] | Copy from the outbox, reconciliation, retention and deletion. |
//! | [`staged`] | Local copies for restore, inspection and verification. |
//! | [`switch`] | A change between two locations. |

use std::path::{Path, PathBuf};

pub mod catalog;
pub mod io;
pub mod publish;
pub mod setup;
pub mod staged;
pub mod switch;
#[cfg(test)]
mod tests;

pub use catalog::{
    catalog_health, catalog_overview, catalog_reveal_name, list_catalog, pending_count,
    stage_snapshot, waiting_count, CatalogSnapshot, ExternalOverview,
};
pub use io::{CopyStatus, RealIo, Step, StoreIo};
pub use publish::{
    clean_unregistered, clear_external, delete_external, forget_local, publish_pending,
    store_answers, ExternalDeleteSummary,
};
pub use setup::{
    prepare_store, validate_folder, FolderWarning, PreparedStore, ERR_STORE_NEEDS_REPAIR,
};
pub use staged::{clean_staging, record_details, stage_for_read, verify_staged, StagedSnapshot};
pub use switch::{BackupLocation, ChangeOptions, ChangeReport, FolderChange};

/// Folder in app data that holds the catalog and the outbox of each external store.
const LOCAL_DIR: &str = "user-backups";
/// Prefix of the folder the app owns inside the selected folder.
const STORE_PREFIX: &str = "fenmark-";

/// Where the user backups of one journal live when the user selected a folder.
///
/// A separate type from [`super::UserBackupsDir`] on purpose: an external path must never
/// reach the functions that treat a backups directory as local.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalStore {
    journal_id: String,
    selected: PathBuf,
    local: PathBuf,
}

impl ExternalStore {
    /// Builds the location without any I/O.
    ///
    /// The journal id becomes a folder name in a folder that others can see, so only an id
    /// that is already a safe path component is accepted.
    pub fn new(app: &Path, journal_id: &str, selected: &Path) -> Result<Self, String> {
        if super::journal_key(Some(journal_id))? != journal_id {
            return Err("Invalid journal identifier".into());
        }
        if !selected.is_absolute() {
            return Err("Path must be absolute".into());
        }
        Ok(Self {
            journal_id: journal_id.to_owned(),
            selected: selected.to_owned(),
            local: app.join(LOCAL_DIR).join(journal_id),
        })
    }

    pub fn journal_id(&self) -> &str {
        &self.journal_id
    }

    /// The folder exactly as the user selected it.
    pub fn selected(&self) -> &Path {
        &self.selected
    }

    /// The folder the app owns inside [`Self::selected`].
    pub fn dir(&self) -> PathBuf {
        self.selected
            .join(format!("{STORE_PREFIX}{}", self.journal_id))
    }

    /// The local folder with the catalog and the outbox.
    pub fn local_dir(&self) -> &Path {
        &self.local
    }

    /// The local folder with the backups that wait for [`Self::dir`].
    pub fn outbox(&self) -> PathBuf {
        self.local.join("outbox")
    }

    /// App data folder; the local folder is always `<app>/user-backups/<id>`.
    pub(crate) fn staging(&self) -> PathBuf {
        let app = self.local.ancestors().nth(2).unwrap_or(&self.local);
        app.join(staged::STAGING_DIR)
    }
}

/// Whether `path` is inside a location that belongs to the external stores: a store folder of
/// a registered journal, the catalogs and outboxes, or the staging folder.
///
/// Never touches the selected folder: it compares the selected path and the canonical path
/// that setup saved in the catalog. Only the local app data folder is resolved.
pub fn is_external_location(app: &Path, path: &Path) -> bool {
    let mut roots = vec![app.join(LOCAL_DIR), app.join(staged::STAGING_DIR)];
    if let Ok(app) = app.canonicalize() {
        roots.push(app.join(LOCAL_DIR));
        roots.push(app.join(staged::STAGING_DIR));
    }
    for journal in crate::config::strict_journals(app).unwrap_or_default() {
        if let Some(store) = crate::config::external_store(app, &journal) {
            roots.push(store.dir());
            roots.extend(catalog::saved_canonical_dir(&store));
        }
    }
    let target = without_verbatim(path);
    roots
        .iter()
        .any(|root| within(&target, &without_verbatim(root)))
}

/// Component-wise "`path` is `root` or below it", without case on Windows and macOS.
pub(crate) fn within(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    root.components().all(|r| {
        path.next().is_some_and(|p| {
            if cfg!(any(windows, target_os = "macos")) {
                p.as_os_str().to_string_lossy().to_lowercase()
                    == r.as_os_str().to_string_lossy().to_lowercase()
            } else {
                p == r
            }
        })
    })
}

/// Drops the `\\?\` form that `canonicalize` returns on Windows, so that a selected path and a
/// canonical path of the same folder compare equal.
pub(crate) fn without_verbatim(path: &Path) -> PathBuf {
    if !cfg!(windows) {
        return path.to_owned();
    }
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_owned()
    }
}
