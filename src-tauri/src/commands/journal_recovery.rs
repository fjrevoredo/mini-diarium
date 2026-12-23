//! Commands that turn a backup file into a new journal, for a user who has only the file.
//!
//! The user confirms in two steps, so the checked copy waits in the backend between them. The
//! frontend gets a random token and never the place of the copy or a key.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use log::{info, warn};
use tauri::{AppHandle, Manager, State};

use super::auth::{
    auto_lock_diary_if_unlocked, register_journal, switch_journal_inner, validate_registration,
    DiaryState,
};
use super::run_blocking;
use crate::backup::recovery::{publish_recovery, stage_recovery, PreparedRecovery, RecoveryInfo};
use crate::config::JournalInfo;

const ERR_NO_RECOVERY: &str = "This recovery is no longer open. Select the backup file again";

/// The one recovery that waits for the second step.
pub(crate) struct OpenRecovery {
    token: String,
    prepared: Arc<PreparedRecovery>,
}

#[derive(Debug, serde::Serialize)]
pub struct RecoveryOffer {
    pub token: String,
    #[serde(flatten)]
    pub info: RecoveryInfo,
}

/// Copies and checks the backup file at `path`. The file itself is only read. A new
/// preparation replaces an open one.
#[tauri::command]
pub async fn prepare_journal_recovery(
    path: String,
    app: AppHandle,
) -> Result<RecoveryOffer, String> {
    run_blocking(app, move |app| {
        prepare_inner(PathBuf::from(path), &app.state::<DiaryState>())
    })
    .await
}

pub(crate) fn prepare_inner(source: PathBuf, state: &DiaryState) -> Result<RecoveryOffer, String> {
    if !source.is_absolute() {
        return Err("Path must be absolute".into());
    }
    let app = state.app_data_dir.clone();
    let staged = state
        .external
        .unbound()
        .run(move |io| stage_recovery(&app, &source, io))?;
    // On the local copy, so without the time limit: the check of a large journal is slow.
    let prepared = staged.check(&state.app_data_dir)?;
    let token = hex::encode(rand::random::<[u8; 16]>());
    let info = prepared.info().clone();
    *state
        .recovery
        .lock()
        .map_err(|_| "Journal state lock failed")? = Some(OpenRecovery {
        token: token.clone(),
        prepared: Arc::new(prepared),
    });
    Ok(RecoveryOffer { token, info })
}

/// Writes the prepared journal to `folder`, adds it to the list and selects it. The normal
/// unlock screen opens it. After an error the recovery stays open for another try.
#[tauri::command]
pub async fn finish_journal_recovery(
    token: String,
    name: String,
    folder: String,
    filename: String,
    app: AppHandle,
) -> Result<JournalInfo, String> {
    run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        finish_inner(&token, name, folder, filename, &state, || {
            auto_lock_diary_if_unlocked(state.clone(), app.clone(), "journal recovery").map(|_| ())
        })
    })
    .await
}

/// A new journal file without a registration. Removed on drop.
struct NewFile(Option<PathBuf>);

impl Drop for NewFile {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            if std::fs::remove_file(path).is_err() {
                warn!("An unused journal file could not be removed");
            }
        }
    }
}

pub(crate) fn finish_inner(
    token: &str,
    name: String,
    folder: String,
    filename: String,
    state: &DiaryState,
    lock_open_journal: impl Fn() -> Result<(), String>,
) -> Result<JournalInfo, String> {
    let prepared = {
        let open = state
            .recovery
            .lock()
            .map_err(|_| "Journal state lock failed")?;
        open.as_ref()
            .filter(|r| r.token == token)
            .map(|r| Arc::clone(&r.prepared))
            .ok_or(ERR_NO_RECOVERY)?
    };
    let _no_jobs = state.jobs.close();
    lock_open_journal()?;

    let (app, dir, file) = (
        state.app_data_dir.clone(),
        PathBuf::from(&folder),
        filename.clone(),
    );
    let copy = Arc::clone(&prepared);
    let mut written = state.external.unbound().run(move |io| {
        validate_registration(&app, Path::new(&dir), Some(&file))?;
        publish_recovery(&copy, &dir, &file, io).map(|path| NewFile(Some(path)))
    })?;
    let info = register_journal(
        name,
        folder,
        Some(filename),
        prepared.local_key().map(str::to_owned),
        &state.app_data_dir,
    )?;
    written.0 = None;
    // The journal is in the list now, so nothing from here on may report a failed recovery.
    // Locks again, because the copy can take long and the selection must not change under an
    // open journal.
    let selected = cancel_inner(token, state)
        .and_then(|()| lock_open_journal())
        .and_then(|()| switch_journal_inner(info.id.clone(), state));
    if selected.is_err() {
        warn!("The recovered journal could not be selected");
    }
    info!("Journal recovered from a backup");
    Ok(info)
}

/// Deletes the copy of an open recovery. Another token changes nothing.
#[tauri::command]
pub fn cancel_journal_recovery(token: String, state: State<DiaryState>) -> Result<(), String> {
    cancel_inner(&token, &state)
}

pub(crate) fn cancel_inner(token: &str, state: &DiaryState) -> Result<(), String> {
    let mut open = state
        .recovery
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    if open.as_ref().is_some_and(|r| r.token == token) {
        *open = None;
    }
    Ok(())
}
