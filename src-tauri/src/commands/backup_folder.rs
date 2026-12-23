//! The command that changes where the user backups of a journal are kept.
//!
//! The copy to the new folder runs without journal locks and can be slow. The change of the
//! setting runs under the locks and uses local files only. Until then the old folder is the
//! current one, and any error removes only what this change created.

use std::path::Path;

use log::info;
use tauri::{AppHandle, Manager};

use super::auth::DiaryState;
use super::backup::{close_matching, open_session, require_journal};
use super::external_backups::FolderOp;
use super::run_blocking;
use crate::backup::external::{
    prepare_store, store_answers, validate_folder, BackupLocation, ChangeOptions, ChangeReport,
    FolderChange, FolderWarning, RealIo,
};
use crate::backup::{ExternalStore, StoreKind};
use crate::config;

/// How often a snapshot that appears during the copy may start another copy.
const MAX_COPY_ROUNDS: usize = 4;

/// The result of a folder change, without a path.
#[derive(Debug, Default, serde::Serialize)]
pub struct FolderChanged {
    /// `false` when the folder was already the current one, for example after a repair.
    pub changed: bool,
    pub warnings: Vec<FolderWarning>,
    #[serde(flatten)]
    pub report: ChangeReport,
}

/// Keeps the user backups of an unlocked journal in `folder`, or beside the journal again when
/// `folder` is `None`. With `rebuild`, a store with a damaged list gets a new one.
#[tauri::command]
pub async fn set_user_backups_folder(
    journal_id: String,
    folder: Option<String>,
    move_existing: bool,
    rebuild: bool,
    app: AppHandle,
) -> Result<FolderChanged, String> {
    run_blocking(app, move |app| {
        set_user_backups_folder_inner(
            &journal_id,
            folder.as_deref().map(Path::new),
            move_existing,
            rebuild,
            &app.state::<DiaryState>(),
        )
    })
    .await
}

/// Undoes the change when it is dropped before the commit. The holder drops it on the thread of
/// a [`FolderOp`], because the folder can block.
struct Uncommitted {
    change: FolderChange,
    committed: bool,
}

impl Drop for Uncommitted {
    fn drop(&mut self) {
        if !self.committed {
            self.change.roll_back(&RealIo);
        }
    }
}

pub(crate) fn set_user_backups_folder_inner(
    id: &str,
    folder: Option<&Path>,
    move_existing: bool,
    rebuild: bool,
    state: &DiaryState,
) -> Result<FolderChanged, String> {
    let session = open_session(state)?.ok_or("Journal must be unlocked")?;
    let old = require_journal(state, id)?.user_location();
    let op = state.external.begin_change(id)?;
    // The change moves the waiting backups itself. New ones wait until the guard drops, and
    // then go to the folder that is current at that time.
    let _frozen = state.external.cancel(id);

    let (new, warnings) = new_location(id, folder, &op, state)?;
    if let (true, Some(store)) = (old == new, new.external().cloned()) {
        // The same folder again: the user repairs the store in it.
        op.run(move |io| prepare_store(&store, rebuild, io).map(|_| ()))?;
        state.external.kick(id);
        return Ok(FolderChanged {
            warnings,
            ..FolderChanged::default()
        });
    }

    let options = ChangeOptions {
        move_existing,
        rebuild,
        old_unavailable: !answers(&old, state),
    };
    let (from, to) = (old.clone(), new.clone());
    let change = op.run(move |io| {
        let change = FolderChange::begin(from, to, options, io)?;
        Ok(change.map(|change| Uncommitted {
            change,
            committed: false,
        }))
    })?;
    let Some(change) = change else {
        return Ok(FolderChanged {
            warnings,
            ..FolderChanged::default()
        });
    };

    let change = copy_and_commit(change, &op, |change| {
        commit(change, id, &new, session, &old, &op, state)
    })?;
    info!("User backups folder changed");
    if new.external().is_some() {
        state.external.kick(id);
    }
    let report = op
        .run(move |io| Ok(change.change.clean_old(io)))
        .unwrap_or(ChangeReport {
            // The setting is saved, so a folder that stops to answer now is not an error.
            old_unavailable: true,
            ..ChangeReport::default()
        });
    Ok(FolderChanged {
        changed: true,
        warnings,
        report,
    })
}

fn new_location(
    id: &str,
    folder: Option<&Path>,
    op: &FolderOp,
    state: &DiaryState,
) -> Result<(BackupLocation, Vec<FolderWarning>), String> {
    let app = state.app_data_dir.clone();
    let Some(chosen) = folder else {
        let dir = config::default_store_on_return(&app, id)?;
        return Ok((BackupLocation::Default(dir), Vec::new()));
    };
    let store = ExternalStore::new(&app, id, chosen)?;
    let (id, chosen) = (id.to_owned(), chosen.to_owned());
    let warnings =
        op.run(move |_| validate_folder(&app, &config::strict_journals(&app)?, &id, &chosen))?;
    Ok((BackupLocation::External(store), warnings))
}

/// Whether the current folder can be used. The check has its own time limit, because a folder
/// that is gone must not stop the change to another one.
fn answers(location: &BackupLocation, state: &DiaryState) -> bool {
    let Some(store) = location.external().cloned() else {
        return true;
    };
    state
        .external
        .unbound()
        .run(move |io| Ok(store_answers(&store, io)))
        .unwrap_or(false)
}

/// Copies without locks, then lets `commit` take the locks. `commit` returns `false` when a new
/// backup appeared during the copy.
fn copy_and_commit(
    mut change: Uncommitted,
    op: &FolderOp,
    commit: impl Fn(&mut Uncommitted) -> Result<bool, String>,
) -> Result<Uncommitted, String> {
    let mut error = String::from("The backups changed during the copy");
    for _ in 0..MAX_COPY_ROUNDS {
        change = op.run(move |io| {
            change.change.copy_new(io)?;
            Ok(change)
        })?;
        match commit(&mut change) {
            Ok(true) => return Ok(change),
            Ok(false) => {}
            Err(e) => {
                error = e;
                break;
            }
        }
    }
    let _ = op.run(move |_| {
        drop(change);
        Ok(())
    });
    Err(error)
}

fn commit(
    change: &mut Uncommitted,
    id: &str,
    new: &BackupLocation,
    session: u64,
    old: &BackupLocation,
    op: &FolderOp,
    state: &DiaryState,
) -> Result<bool, String> {
    let _ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    let paths = require_journal(state, id)?;
    if open_session(state)? != Some(session) || paths.user_location() != *old {
        return Err("Journal selection changed".into());
    }
    op.ensure_active()?;
    if !change.change.is_complete() {
        return Ok(false);
    }
    close_matching(state, StoreKind::User, None)?;
    let folder = new.external().map(ExternalStore::selected);
    change
        .change
        .commit(|| config::set_user_backups_dir(&state.app_data_dir, id, folder))?;
    change.committed = true;

    // From the values in hand: a second read of the configuration could fail, and the session
    // would then keep a folder that is no longer the saved one.
    let mut next = paths;
    if let BackupLocation::Default(dir) = new {
        next.user_backups = dir.clone();
    }
    next.external = new.external().cloned();
    state.publish(next)?;
    Ok(true)
}
