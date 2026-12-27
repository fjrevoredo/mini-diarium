use log::{debug, info, warn};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State, Wry};

use super::DiaryState;
use crate::backup::is_snapshot_file_name;
use crate::config::{self, JournalConfig, JournalInfo};

// Note: #[tauri::command] attributes are applied below, after the inner functions.

/// The journal folder, database path, and backups folder the backend starts with.
///
/// `e2e_dir` (from `MINI_DIARIUM_DATA_DIR`) bypasses journal config. Otherwise this is the
/// active journal, or the first one when no journal is active, or the legacy single-diary
/// folder. A saved filename that is not valid on this host (config.json copied from another
/// OS) is never joined into a path: the backend gets [`DiaryState::placeholder_paths`], which
/// belong to no journal and which the create and unlock commands refuse.
/// `get_active_journal_id` reports no active journal in that case, so the frontend shows the
/// picker, and opening that journal there returns the mapped "Invalid journal filename" error.
pub fn startup_journal_paths(
    app_dir: &Path,
    e2e_dir: Option<PathBuf>,
) -> (PathBuf, PathBuf, PathBuf) {
    let selection = match e2e_dir {
        Some(dir) => config::journal_db_paths(&dir, None).map(|paths| (dir, paths)),
        None => startup_selection(app_dir),
    };
    let (dir, (db, backups)) = selection.unwrap_or_else(|_| {
        warn!("No usable journal selection at startup");
        (
            app_dir.to_path_buf(),
            DiaryState::placeholder_paths(app_dir),
        )
    });
    (dir, db, backups)
}

fn startup_selection(app_dir: &Path) -> Result<(PathBuf, (PathBuf, PathBuf)), String> {
    config::repair_backup_folders(app_dir)?;
    let journals = config::load_journals(app_dir);
    let active = config::load_active_journal_id(app_dir);
    let selected = journals
        .iter()
        .find(|j| Some(&j.id) == active.as_ref())
        .or_else(|| journals.first());
    // A saved journal keeps its folder even when the folder is not reachable. Another folder
    // in its place would open or create a different file under the name of that journal.
    if let Some(journal) = selected {
        return Ok((
            PathBuf::from(&journal.path),
            config::registered_paths(journal)?,
        ));
    }
    let dir = config::load_diary_dir(app_dir)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| app_dir.to_owned());
    let paths = config::journal_db_paths(&dir, None)?;
    Ok((dir, paths))
}

fn list_journals_inner(app_data_dir: &std::path::Path) -> Result<Vec<JournalInfo>, String> {
    let journals = config::load_journals(app_data_dir);
    Ok(journals.iter().map(JournalInfo::from).collect())
}

#[tauri::command]
pub fn list_journals(state: State<DiaryState>) -> Result<Vec<JournalInfo>, String> {
    list_journals_inner(&state.app_data_dir)
}

fn selectable_paths(app: &Path, journal: &JournalConfig) -> Result<super::JournalPaths, String> {
    super::JournalPaths::from_journal(app, journal)
}

/// The active journal's id, or `None` unless its filename and journal key are valid
/// on this host. An empty id (saved when no usable journal is left), an id with no matching
/// journal, and a `config.json` copied from another OS all mean the backend has no journal
/// selected, so the frontend must show the picker instead of a create or unlock screen.
fn get_active_journal_id_inner(app_data_dir: &std::path::Path) -> Result<Option<String>, String> {
    let Some(active_id) = config::load_active_journal_id(app_data_dir) else {
        return Ok(None);
    };
    let usable = config::load_journals(app_data_dir)
        .iter()
        .find(|j| j.id == active_id)
        .is_some_and(|j| selectable_paths(app_data_dir, j).is_ok());
    Ok(usable.then_some(active_id))
}

#[tauri::command]
pub fn get_active_journal_id(state: State<DiaryState>) -> Result<Option<String>, String> {
    active_selection(&state)
}

fn active_selection(state: &DiaryState) -> Result<Option<String>, String> {
    // A failed startup repair can leave a readable config but no usable selection.
    if state.paths()?.db_path == DiaryState::placeholder_paths(&state.app_data_dir).0 {
        return Ok(None);
    }
    get_active_journal_id_inner(&state.app_data_dir)
}

/// Whether registering `dir`/`db_filename` would point a journal at a backup snapshot.
///
/// Snapshots are real, openable databases, so nothing downstream rejects them — but opening
/// one as a journal *mutates it*, destroying the restore point the user was reaching for.
/// Both halves matter: the file may be named `backup-*.db` anywhere, or an ordinary name may
/// sit inside the engine's own `backups/` tree.
fn is_backup_location(dir: &std::path::Path, db_filename: Option<&str>) -> bool {
    if db_filename.is_some_and(is_snapshot_file_name) {
        return true;
    }
    dir.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("backups"))
}

/// The two location rules, split out so they are testable without a matching filesystem —
/// a portal path is not even absolute on Windows, so exercising them through
/// `add_journal_inner` would only ever run on Linux.
///
/// Neither message may start with `"Failed to …"`: `mapTauriError` buckets that prefix as a
/// generic filesystem-permissions failure, which is exactly the mislabelling this fixes.
pub(crate) fn check_journal_location(path: &str, db_filename: Option<&str>) -> Result<(), String> {
    if config::is_portal_path(path) {
        return Err("Path is a temporary sandbox location".to_string());
    }
    if is_backup_location(std::path::Path::new(path), db_filename) {
        return Err("Path is a backup snapshot".to_string());
    }
    Ok(())
}

/// The database filename a journal actually uses — the stored `None` means `diary.db`.
fn effective_db_filename(db_filename: Option<&str>) -> &str {
    match db_filename {
        Some(name) if !name.is_empty() => name,
        _ => "diary.db",
    }
}

/// Whether two paths designate the same folder.
///
/// `canonicalize` is the reliable answer (it resolves `..`, symlinks, and Windows case) but
/// only works on a path that exists, so a lexical comparison backs it up.
fn same_directory(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (a.canonicalize(), b.canonicalize()) {
        return ca == cb;
    }
    if cfg!(windows) {
        a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
    } else {
        a == b
    }
}

/// Windows filenames are case-insensitive; elsewhere they are not.
fn same_db_filename(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

pub(crate) fn validate_destination(
    app: &Path,
    path: &str,
    filename: Option<&str>,
) -> Result<(), String> {
    check_journal_location(path, filename)?;
    let name = effective_db_filename(filename);
    let target = Path::new(path).join(name);
    // The external check is first and reads nothing: a selected backup folder can be a
    // disconnected share. Only a path outside it is resolved.
    let is_external = |p: &Path| crate::backup::is_external_location(app, p);
    if is_external(&target)
        || crate::backup::is_safety_location(app, &target)
        || Path::new(path)
            .canonicalize()
            .is_ok_and(|dir| is_external(&dir.join(name)))
    {
        return Err("Path is a backup snapshot".into());
    }
    Ok(())
}

pub(crate) fn validate_registration(
    app: &Path,
    dir: &Path,
    filename: Option<&str>,
) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("Path must be absolute".into());
    }
    if let Some(name) = filename {
        config::validate_db_filename(name)?;
    }
    validate_destination(app, &dir.to_string_lossy(), filename)?;
    if !dir.is_dir() {
        return Err("Directory does not exist".into());
    }
    Ok(())
}

fn add_journal_inner(
    name: String,
    path: String,
    db_filename: Option<String>,
    app_data_dir: &std::path::Path,
) -> Result<JournalInfo, String> {
    register_journal(name, path, db_filename, None, app_data_dir)
}

/// Adds a journal to the list. `auto_key` is the device key of a journal without a password.
pub(crate) fn register_journal(
    name: String,
    path: String,
    db_filename: Option<String>,
    auto_key: Option<String>,
    app_data_dir: &std::path::Path,
) -> Result<JournalInfo, String> {
    validate_registration(app_data_dir, Path::new(&path), db_filename.as_deref())?;

    let journal = config::mutate_journals(app_data_dir, true, |journals, active_id| {
        let dir = Path::new(&path);
        let new_db = effective_db_filename(db_filename.as_deref());
        // Two entries pointing at one database is a broken flow, not a second journal: unlocking
        // the newcomer asks for the *first* journal's password under the second journal's name.
        // The message must not start with "Failed to …" — mapTauriError buckets that as a
        // filesystem-permissions failure.
        if journals.iter().any(|j| {
            same_directory(Path::new(&j.path), dir)
                && same_db_filename(effective_db_filename(j.db_filename.as_deref()), new_db)
        }) {
            return Err("Journal is already in your list".to_string());
        }

        let id = config::generate_journal_id();
        let mut journal = JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: id.clone(),
            name,
            path,
            auto_key,
            // Only the exact default is stored as `None`: on a case-sensitive filesystem
            // `Diary.db` is a different file, so folding it into the default would rewrite it.
            db_filename: db_filename.filter(|s| s != "diary.db"),
            require_all_auth: None,
        };
        config::assign_backup_folder(&mut journal, journals, true)?;
        journals.push(journal.clone());

        // Use existing active_id if set and non-empty; otherwise promote the new journal.
        if active_id.as_deref().is_none_or(str::is_empty) {
            *active_id = Some(id);
        }
        Ok((true, journal))
    })?;

    info!("Journal added");
    Ok(JournalInfo::from(&journal))
}

#[tauri::command]
pub fn add_journal(
    name: String,
    path: String,
    db_filename: Option<String>,
    state: State<DiaryState>,
) -> Result<JournalInfo, String> {
    add_journal_inner(name, path, db_filename, &state.app_data_dir)
}

/// Whether `dir` can be created *and written to*.
///
/// The write probe is the point. A directory can exist and still reject writes — a read-only
/// home, a sandbox that maps the path without granting access, a folder the user denied — and
/// `create_dir_all` reports every one of those as success.
fn ensure_usable_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".mini-diarium-write-probe");
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Resolves and creates the default journal folder. `documents_dir` is passed in rather than
/// looked up so this is testable without an `AppHandle`.
///
/// Falls back to the app's own data folder when the preferred location is unusable. Without
/// that fallback an unwritable Documents folder leaves the picker's Location field empty and
/// its **Add** button disabled — a create form that cannot create anything. Flatpak, where the
/// sandbox holds no filesystem permission, is the reported case; a read-only home or a denied
/// Documents folder on any OS produces the same dead end.
fn get_default_journal_dir_inner(
    app_data_dir: &std::path::Path,
    documents_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    // Created eagerly: the picker shows this path as an accomplished fact, and `add_journal`
    // rejects a directory that does not exist.
    let preferred = config::default_journal_dir(app_data_dir, documents_dir, |p| p.is_dir());
    let dir = if ensure_usable_dir(&preferred) {
        preferred
    } else {
        let fallback = config::default_journal_dir(app_data_dir, None, |p| p.is_dir());
        if documents_dir.is_none() || !ensure_usable_dir(&fallback) {
            // No path in the message: `Failed to create` routes it to the frontend's
            // filesystem bucket, which is what this genuinely is.
            return Err("Failed to create the default journal folder".to_string());
        }
        // Path-free at warn level (Gotcha #10); the detail belongs in debug.
        warn!("Preferred default journal folder is not usable; using the app data folder");
        debug!(
            "Default journal folder fallback: {} -> {}",
            preferred.display(),
            fallback.display()
        );
        fallback
    };
    dir.to_str()
        .map(str::to_string)
        .ok_or_else(|| "Default journal folder path is not valid UTF-8".to_string())
}

/// Returns a ready-to-use folder for a new journal, creating it if needed.
///
/// Non-Flatpak platforms use this to pre-fill a native save dialog's `defaultPath`, which the
/// user still sees and can redirect. Flatpak's dialog-free create form pre-fills its Location
/// field from this instead, since a native save dialog there can hand back an unusable
/// temporary portal path (KI-10) — Browse… is still offered there and still overrides it.
#[tauri::command]
pub fn get_default_journal_dir(
    app: AppHandle<Wry>,
    state: State<DiaryState>,
) -> Result<String, String> {
    get_default_journal_dir_inner(
        &state.app_data_dir,
        app.path().document_dir().ok().as_deref(),
    )
}

fn remove_journal_inner(id: String, state: &DiaryState) -> Result<(), String> {
    let app = &state.app_data_dir;
    let current_journal_id = state.paths()?.journal_id;
    let next = config::mutate_journals(app, false, |journals, active_id| {
        let mut matches = journals
            .iter()
            .enumerate()
            .filter_map(|(i, j)| (j.id == id).then_some(i));
        let idx = match (matches.next(), matches.next()) {
            (Some(i), None) => i,
            (None, _) => return Err("Journal not found".to_string()),
            (Some(_), Some(_)) => return Err("Ambiguous journal ID in configuration".to_string()),
        };

        journals.remove(idx);
        let was_selected = current_journal_id.as_deref() == Some(id.as_str())
            || active_id.as_deref() == Some(id.as_str());
        if !was_selected {
            return Ok((true, None));
        }

        // An invalid replacement must return the user to the picker, even if
        // other journals remain registered.
        let replacement = match journals.first().and_then(|j| selectable_paths(app, j).ok()) {
            Some(paths) => paths,
            None => {
                let (db, user) = DiaryState::placeholder_paths(app);
                super::JournalPaths::build(app, db, user, None)?
            }
        };
        *active_id = Some(replacement.journal_id.clone().unwrap_or_default());
        Ok((true, Some(replacement)))
    })?;

    if let Some(paths) = next {
        state.publish(paths)?;
    }
    Ok(())
}

const ERR_WAITING_NOT_CONFIRMED: &str = "Backups that wait on this device were not confirmed";

/// The local data of a backup folder, also when the saved folder setting is missing or not
/// usable on this device. The setting does not say whether backups wait.
fn local_backup_data(id: &str, state: &DiaryState) -> Option<crate::backup::ExternalStore> {
    crate::backup::ExternalStore::new(&state.app_data_dir, id, &state.app_data_dir).ok()
}

pub(crate) fn count_waiting_backups_inner(id: &str, state: &DiaryState) -> Result<usize, String> {
    local_backup_data(id, state).map_or(Ok(0), |s| crate::backup::external::waiting_count(&s))
}

/// Backups that are only on this device.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct WaitingBackups {
    pub path: String,
    pub count: usize,
}

/// Where the backups of one journal are, for the user. Like the journal path in the picker, it
/// needs no unlocked journal. The lock screen does not ask for it.
#[derive(Debug, serde::Serialize)]
pub struct BackupPlaces {
    /// The folder that the user selected, or `None` for the default place.
    pub selected: Option<String>,
    /// The folder with the user backups. `None` when the saved journal path is not usable here.
    pub user: Option<String>,
    /// `None` when there are no safety backups.
    pub safety: Option<String>,
    /// `None` when no backup waits.
    pub waiting: Option<WaitingBackups>,
}

/// Uses only local data and saved settings, so a drive that does not answer cannot block it.
#[tauri::command]
pub fn get_backup_places(
    journal_id: String,
    state: State<DiaryState>,
) -> Result<BackupPlaces, String> {
    backup_places(&journal_id, &state)
}

pub(crate) fn backup_places(id: &str, state: &DiaryState) -> Result<BackupPlaces, String> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let journals = config::strict_journals(&state.app_data_dir)?;
    let journal = journals
        .iter()
        .find(|j| j.id == id)
        .ok_or("Journal not found")?;
    let count = count_waiting_backups_inner(id, state)?;
    let waiting = local_backup_data(id, state)
        .filter(|_| count > 0)
        .map(|store| WaitingBackups {
            path: text(&store.outbox()),
            count,
        });
    let Ok(paths) = selectable_paths(&state.app_data_dir, journal) else {
        return Ok(BackupPlaces {
            selected: None,
            user: None,
            safety: None,
            waiting,
        });
    };
    // A folder that cannot be read may hold backups, so its place is shown too.
    let has_safety =
        crate::backup::list_snapshots(&paths.safety_backups).map_or(true, |list| !list.is_empty());
    let user = match &paths.external {
        Some(store) => store.dir(),
        None => paths.user_backups,
    };
    Ok(BackupPlaces {
        selected: paths.external.as_ref().map(|s| text(s.selected())),
        user: Some(text(&user)),
        safety: has_safety.then(|| text(&paths.safety_backups)),
        waiting,
    })
}

/// `delete_waiting_backups` is the number of waiting backups that the user agreed to delete.
/// The removal is refused when more of them wait.
#[tauri::command]
pub async fn remove_journal(
    id: String,
    delete_safety_backups: Option<bool>,
    delete_waiting_backups: Option<usize>,
    app: AppHandle,
) -> Result<bool, String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        remove_registration(
            &id,
            delete_safety_backups.unwrap_or_default(),
            delete_waiting_backups.unwrap_or_default(),
            &state,
            || {
                super::auto_lock_diary_if_unlocked(state.clone(), app.clone(), "journal removal")
                    .map(|_| ())
            },
        )
    })
    .await
}

pub(crate) fn remove_registration(
    id: &str,
    delete_safety: bool,
    confirmed_waiting: usize,
    state: &DiaryState,
    lock: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let selected = is_selected(
        state,
        id,
        config::load_active_journal_id(&state.app_data_dir).as_deref(),
    )?;
    let _sel_tx = selected.then(|| state.begin_selection_transition());
    let _no_jobs = selected.then(|| state.jobs.close());
    if selected {
        lock()?;
    }
    let _ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    // The local data of the external store goes away with the registration, and a late copy
    // must not write it again. The files in the selected folder stay.
    let store = local_backup_data(id, state);
    let _frozen = store.as_ref().map(|_| state.external.cancel(id));
    if count_waiting_backups_inner(id, state)? > confirmed_waiting {
        return Err(ERR_WAITING_NOT_CONFIRMED.into());
    }
    remove_journal_inner(id.to_owned(), state)?;
    crate::backup::FailureRecord::forget_journal(&state.app_data_dir, id);
    if let Some(store) = &store {
        crate::backup::external::forget_local(store);
    }
    info!("Journal removed");
    Ok(delete_safety && crate::backup::remove_safety_copies(&state.app_data_dir, id).is_err())
}

fn is_selected(state: &DiaryState, id: &str, saved: Option<&str>) -> Result<bool, String> {
    Ok(state.paths()?.journal_id.as_deref() == Some(id) || saved == Some(id))
}

fn rename_journal_inner(
    id: String,
    name: String,
    app_data_dir: &std::path::Path,
) -> Result<(), String> {
    config::rename_journal(app_data_dir, &id, name)?;
    info!("Journal renamed");
    Ok(())
}

#[tauri::command]
pub fn rename_journal(id: String, name: String, state: State<DiaryState>) -> Result<(), String> {
    rename_journal_inner(id, name, &state.app_data_dir)
}

pub(crate) fn switch_journal_inner(id: String, state: &DiaryState) -> Result<(), String> {
    let _sel_tx = state.begin_selection_transition();
    let _no_jobs = state.jobs.close();
    let _ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    // Single serialized read-validate-write; publish in-memory paths only after persistence.
    let journal = config::select_active_journal(&state.app_data_dir, &id)?;
    let next = selectable_paths(&state.app_data_dir, &journal)?;
    state.publish(next)?;
    info!("Switched to journal");
    Ok(())
}

#[tauri::command]
pub async fn switch_journal(id: String, app: AppHandle) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        // One guard for both steps, so that no job or unlock starts between auto-lock and publish.
        let _sel_tx = state.begin_selection_transition();
        let _no_jobs = state.jobs.close();
        // Auto-lock if unlocked
        super::auto_lock_diary_if_unlocked(state.clone(), app.clone(), "journal switch")?;
        switch_journal_inner(id, &state)
    })
    .await
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TestEnv {
        temp_dir: tempfile::TempDir,
        state: DiaryState,
        app_dir: PathBuf,
    }

    fn make_test_env(name: &str) -> TestEnv {
        let temp_dir = tempfile::Builder::new()
            .prefix(&format!("mini-diarium-auth-journals-{name}-"))
            .tempdir()
            .unwrap();
        let app_data_dir = temp_dir.path().join("app-data");
        fs::create_dir_all(&app_data_dir).unwrap();
        let db_path = temp_dir.path().join("diary.db");
        let backups_dir = temp_dir.path().join("backups").join("diary");
        let state = DiaryState::new(db_path, backups_dir, app_data_dir.clone());

        TestEnv {
            temp_dir,
            state,
            app_dir: app_data_dir,
        }
    }

    fn make_journal_dir(env: &TestEnv, name: &str) -> PathBuf {
        let dir = env.temp_dir.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_add_journal_inner() {
        let env = make_test_env("add");
        let journal_dir = make_journal_dir(&env, "journal");

        let result = add_journal_inner(
            "Test Journal".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        );
        assert!(result.is_ok());
        let journal = result.unwrap();
        assert_eq!(journal.name, "Test Journal");
        assert_eq!(journal.id.len(), 16);

        let journals = config::load_journals(&env.app_dir);
        assert_eq!(journals.len(), 1);
    }

    #[test]
    fn test_add_journal_rejects_relative_path() {
        let env = make_test_env("add_relative");

        let result = add_journal_inner(
            "Bad".to_string(),
            "relative/path".to_string(),
            None,
            &env.app_dir,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("absolute"));
    }

    /// The document-portal handle that left a Flathub user unable to reopen his journal.
    #[test]
    fn test_rejects_document_portal_path() {
        let err = check_journal_location("/run/user/1000/doc/abc123", None).unwrap_err();
        assert!(err.contains("sandbox"), "unexpected error: {err}");
        // The message must not fall into mapTauriError's filesystem-permissions bucket.
        assert!(!err.starts_with("Failed to"), "wrong error bucket: {err}");

        assert!(check_journal_location("/run/user/1000/doc", None).is_err());
        assert!(check_journal_location("/run/flatpak/doc/abc123", None).is_err());
    }

    /// Over-matching would lock users out of ordinary folders, so the negative cases are
    /// as load-bearing as the positive ones.
    #[test]
    fn test_accepts_paths_that_only_look_like_portal_handles() {
        assert!(check_journal_location("/run/user/1000/journals", None).is_ok());
        assert!(check_journal_location("/run/user/1000", None).is_ok());
        assert!(check_journal_location("/run/user", None).is_ok());
        assert!(check_journal_location("/home/jon/Documents/doc/journal", None).is_ok());
        assert!(check_journal_location("/home/jon/run/user/1000/doc/x", None).is_ok());
    }

    #[test]
    fn test_rejects_backup_snapshot_by_filename_or_directory() {
        let by_name =
            check_journal_location("/home/jon/journal", Some("backup-2026-08-07-10h30m00.db"))
                .unwrap_err();
        assert!(by_name.contains("backup"), "unexpected error: {by_name}");
        assert!(!by_name.starts_with("Failed to"));

        let by_dir = check_journal_location("/home/jon/journal/backups/diary", Some("diary.db"))
            .unwrap_err();
        assert!(by_dir.contains("backup"), "unexpected error: {by_dir}");
    }

    #[test]
    fn test_accepts_names_that_merely_contain_backup() {
        assert!(
            check_journal_location("/home/jon/My Backups Of Nothing", Some("diary.db")).is_ok()
        );
        assert!(check_journal_location("/home/jon/journal", Some("backup-notes.txt")).is_ok());
        assert!(check_journal_location("/home/jon/journal", Some("my-backup.db")).is_ok());
    }

    #[test]
    fn test_default_journal_dir_is_created_and_usable() {
        let env = make_test_env("default_dir");
        let documents = env.temp_dir.path().join("Documents");

        let dir = get_default_journal_dir_inner(&env.app_dir, Some(&documents)).unwrap();

        assert!(
            std::path::Path::new(&dir).is_dir(),
            "the folder must exist — add_journal rejects a directory that does not"
        );
        // The whole point: the pre-filled location must survive add_journal's own checks.
        assert!(check_journal_location(&dir, Some("diary.db")).is_ok());
        assert_eq!(std::path::Path::new(&dir), documents.join("Fenmark"));
    }

    #[test]
    fn test_default_journal_dir_reuses_existing_legacy_folder() {
        let env = make_test_env("default_dir_legacy");
        let documents = env.temp_dir.path().join("Documents");
        let legacy = documents.join("Mini Diarium");
        fs::create_dir_all(&legacy).unwrap();

        let dir = get_default_journal_dir_inner(&env.app_dir, Some(&documents)).unwrap();

        assert_eq!(std::path::Path::new(&dir), legacy);
        assert!(
            !documents.join("Fenmark").exists(),
            "an existing user must not get a second, empty folder"
        );
    }

    #[test]
    fn test_default_journal_dir_falls_back_when_documents_is_unavailable() {
        let env = make_test_env("default_dir_fallback");

        let dir = get_default_journal_dir_inner(&env.app_dir, None).unwrap();

        assert!(std::path::Path::new(&dir).is_dir());
        assert_eq!(std::path::Path::new(&dir), env.app_dir.join("journals"));
    }

    /// The regression the adversarial review asked for: a Documents folder that cannot be
    /// created must not leave the picker with an empty Location and a disabled Add button.
    /// Pointing `documents_dir` below a *file* makes `create_dir_all` fail on every platform,
    /// which is the same dead end a denied or read-only Documents folder produces.
    #[test]
    fn test_default_journal_dir_falls_back_when_documents_is_unusable() {
        let env = make_test_env("default_dir_denied");
        let blocker = env.temp_dir.path().join("not-a-directory");
        fs::write(&blocker, b"file").unwrap();
        let documents = blocker.join("Documents");

        let dir = get_default_journal_dir_inner(&env.app_dir, Some(&documents)).unwrap();

        assert_eq!(std::path::Path::new(&dir), env.app_dir.join("journals"));
        assert!(
            std::path::Path::new(&dir).is_dir(),
            "the fallback must be usable, not just named"
        );
        // The whole point of the fallback: the result has to survive add_journal's own checks.
        assert!(check_journal_location(&dir, Some("diary.db")).is_ok());
    }

    /// P2: the location check must run *before* the filesystem probe. A non-existent directory
    /// carrying a snapshot filename proves the ordering on every platform — an expired portal
    /// handle is likewise gone from disk, which is what made the old ordering miss it.
    #[test]
    fn test_location_check_precedes_the_existence_check() {
        let env = make_test_env("order_backup");
        let missing = env.temp_dir.path().join("gone");

        let err = add_journal_inner(
            "Snapshot".to_string(),
            missing.to_str().unwrap().to_string(),
            Some("backup-2026-08-07-10h30m00.db".to_string()),
            &env.app_dir,
        )
        .unwrap_err();

        assert!(err.contains("backup"), "unexpected error: {err}");
    }

    /// The reported case itself: an expired `/run/user/<uid>/doc/…` handle is absent from disk.
    /// Only meaningful on Unix — that path is not absolute on Windows.
    #[cfg(unix)]
    #[test]
    fn test_expired_portal_path_reports_the_portal_error_not_a_missing_directory() {
        let env = make_test_env("order_portal");

        let err = add_journal_inner(
            "Expired".to_string(),
            "/run/user/1000/doc/expired".to_string(),
            None,
            &env.app_dir,
        )
        .unwrap_err();

        assert!(err.contains("sandbox"), "unexpected error: {err}");
    }

    #[test]
    fn test_an_ordinary_missing_directory_still_reports_that_it_is_missing() {
        let env = make_test_env("order_missing");
        let missing = env.temp_dir.path().join("gone");

        let err = add_journal_inner(
            "Missing".to_string(),
            missing.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap_err();

        assert!(err.contains("does not exist"), "unexpected error: {err}");
    }

    /// P1: two config entries pointing at one database would ask for the first journal's
    /// password under the second journal's name.
    #[test]
    fn test_add_journal_rejects_a_duplicate_location() {
        let env = make_test_env("add_duplicate");
        let journal_dir = make_journal_dir(&env, "journal");
        let path = journal_dir.to_str().unwrap().to_string();

        add_journal_inner("First".to_string(), path.clone(), None, &env.app_dir).unwrap();

        let err = add_journal_inner("Second".to_string(), path.clone(), None, &env.app_dir)
            .expect_err("a second journal on the same database must be refused");
        assert!(err.contains("already in your list"), "unexpected: {err}");
        // Must not be bucketed as a filesystem-permissions failure by mapTauriError.
        assert!(!err.starts_with("Failed to"), "wrong error bucket: {err}");
        assert_eq!(
            config::load_journals(&env.app_dir).len(),
            1,
            "a rejected journal must not be persisted"
        );

        // An explicit "diary.db" is the same database as no filename at all.
        assert!(add_journal_inner(
            "Third".to_string(),
            path.clone(),
            Some("diary.db".to_string()),
            &env.app_dir,
        )
        .is_err());

        // A different database in the same folder is a genuinely different journal.
        assert!(add_journal_inner(
            "Other".to_string(),
            path,
            Some("work.db".to_string()),
            &env.app_dir,
        )
        .is_ok());
    }

    #[test]
    fn test_add_journal_rejects_a_snapshot_end_to_end() {
        let env = make_test_env("add_backup_name");
        let journal_dir = make_journal_dir(&env, "journal");

        let result = add_journal_inner(
            "Snapshot".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            Some("backup-2026-08-07-10h30m00.db".to_string()),
            &env.app_dir,
        );

        assert!(result.unwrap_err().contains("backup"));
        assert!(
            config::load_journals(&env.app_dir).is_empty(),
            "a rejected journal must not be persisted"
        );
    }

    #[test]
    fn test_add_journal_still_accepts_a_normal_directory() {
        // Guard against the new rules over-matching: the common path must stay open.
        let env = make_test_env("add_normal");
        let journal_dir = make_journal_dir(&env, "My Backups Of Nothing");

        let result = add_journal_inner(
            "Normal".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            Some("diary.db".to_string()),
            &env.app_dir,
        );
        assert!(result.is_ok(), "unexpected rejection: {result:?}");
    }

    /// Free-text filename input (the Flatpak create form) carries none of the validation a
    /// native save dialog would have applied, so `add_journal_inner` must refuse a bad name
    /// itself — and refuse it, not rewrite it.
    #[test]
    fn test_add_journal_rejects_an_invalid_db_filename() {
        let env = make_test_env("add_invalid_filename");
        let journal_dir = make_journal_dir(&env, "journal");

        let err = add_journal_inner(
            "Escaped".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            Some("../../etc/passwd.db".to_string()),
            &env.app_dir,
        )
        .unwrap_err();

        assert_eq!(err, "Invalid journal filename");
        assert!(
            config::load_journals(&env.app_dir).is_empty(),
            "a rejected journal must not be persisted"
        );
    }

    /// Registers `filename` in a fresh folder and returns the filename `config.json` stored.
    fn register_and_read_back(env_name: &str, filename: &str) -> Option<String> {
        let env = make_test_env(env_name);
        let journal_dir = make_journal_dir(&env, "journal");

        let journal = add_journal_inner(
            "Picked".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            Some(filename.to_string()),
            &env.app_dir,
        )
        .unwrap_or_else(|e| panic!("{filename:?} was refused: {e}"));

        assert_eq!(journal.db_filename, filename);
        config::load_journals(&env.app_dir)[0].db_filename.clone()
    }

    /// The picker checks the exact path it registers, so the stored name must be the picked one.
    #[test]
    fn test_add_journal_keeps_a_long_filename_unchanged() {
        let filename = format!("{}.db", "a".repeat(65));

        let stored = register_and_read_back("add_long_filename", &filename);

        assert_eq!(stored.as_deref(), Some(filename.as_str()));
    }

    /// Only the exact default is folded into `None`; a case variant is a different file on a
    /// case-sensitive filesystem.
    #[test]
    fn test_add_journal_keeps_case_variants_of_the_default_filename() {
        for (i, filename) in ["diary.DB", "Diary.db", "DIARY.DB"].into_iter().enumerate() {
            let stored = register_and_read_back(&format!("add_case_{i}"), filename);

            assert_eq!(stored.as_deref(), Some(filename));
        }
        // The exact default still round-trips as the absent value.
        assert_eq!(register_and_read_back("add_case_default", "diary.db"), None);
    }

    /// The picked file, existing on disk under an upper-case name, is the one the backend opens.
    #[test]
    fn test_switch_uses_an_upper_case_filename_unchanged() {
        let env = make_test_env("switch_upper_case");
        let dir = make_journal_dir(&env, "journal");
        fs::write(dir.join("Diary.DB"), b"").unwrap();

        let journal = add_journal_inner(
            "Upper".to_string(),
            dir.to_str().unwrap().to_string(),
            Some("Diary.DB".to_string()),
            &env.app_dir,
        )
        .unwrap();
        switch_journal_inner(journal.id, &env.state).unwrap();

        assert_eq!(
            env.state.paths.lock().unwrap().db_path,
            dir.join("Diary.DB")
        );
        assert_eq!(
            env.state.paths.lock().unwrap().user_backups,
            dir.join("backups").join("Diary")
        );
    }

    /// Writes a config whose only journal carries `db_filename`, as if copied from another OS.
    fn save_foreign_journal(env: &TestEnv, dir: &Path, db_filename: &str, active: bool) -> String {
        let journal = JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "foreignjournal01".to_string(),
            name: "Foreign".to_string(),
            path: dir.to_str().unwrap().to_string(),
            auto_key: None,
            db_filename: Some(db_filename.to_string()),
            require_all_auth: None,
        };
        let active_id = if active {
            journal.id.clone()
        } else {
            String::new()
        };
        config::save_journals(&env.app_dir, std::slice::from_ref(&journal), &active_id).unwrap();
        journal.id
    }

    /// Saved filenames that leave the journal folder once joined on this host.
    fn foreign_filenames() -> Vec<&'static str> {
        let mut names = vec!["..\\outside.db", "..", "sub/outside.db"];
        if cfg!(windows) {
            // A drive-relative prefix and an alternate data stream: one legal name on Unix.
            names.extend(["C:outside.db", "diary.db:stream"]);
        }
        names
    }

    #[test]
    fn test_switch_refuses_a_saved_filename_invalid_on_this_host() {
        for (i, filename) in foreign_filenames().into_iter().enumerate() {
            let env = make_test_env(&format!("switch_foreign_{i}"));
            let dir = make_journal_dir(&env, "journal");
            let before = env.state.paths.lock().unwrap().db_path.clone();
            let id = save_foreign_journal(&env, &dir, filename, false);

            let err = switch_journal_inner(id, &env.state).unwrap_err();

            assert_eq!(err, "Invalid journal filename", "for {filename:?}");
            assert_eq!(
                env.state.paths.lock().unwrap().db_path,
                before,
                "for {filename:?}"
            );
            assert_eq!(
                config::load_active_journal_id(&env.app_dir).as_deref(),
                Some("")
            );
        }
    }

    #[test]
    fn test_invalid_saved_filename_is_not_reported_as_the_active_journal() {
        let env = make_test_env("active_foreign");
        let dir = make_journal_dir(&env, "journal");
        save_foreign_journal(&env, &dir, "..\\outside.db", true);

        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);
    }

    /// A 220-byte name: refused for a new journal, but older versions registered such names, so
    /// a saved one must keep working.
    fn legacy_long_filename() -> String {
        format!("{}.db", "a".repeat(217))
    }

    #[test]
    fn test_a_saved_legacy_long_filename_stays_usable() {
        let env = make_test_env("legacy_long_filename");
        let dir = make_journal_dir(&env, "journal");
        let filename = legacy_long_filename();
        assert_eq!(filename.len(), 220);
        let id = save_foreign_journal(&env, &dir, &filename, true);

        let (_, db_path, _) = startup_journal_paths(&env.app_dir, None);
        assert_eq!(db_path, dir.join(&filename));
        assert_eq!(
            get_active_journal_id_inner(&env.app_dir).unwrap(),
            Some(id.clone())
        );
        switch_journal_inner(id, &env.state).unwrap();
        assert_eq!(env.state.paths.lock().unwrap().db_path, dir.join(&filename));
    }

    #[test]
    fn test_add_journal_refuses_a_legacy_long_filename() {
        let env = make_test_env("add_legacy_long_filename");
        let dir = make_journal_dir(&env, "journal");

        let err = add_journal_inner(
            "Long".to_string(),
            dir.to_str().unwrap().to_string(),
            Some(legacy_long_filename()),
            &env.app_dir,
        )
        .unwrap_err();

        assert_eq!(err, "Invalid journal filename");
    }

    /// The looser use-time cap changes only the length rule: a control character and a name
    /// over that cap are still refused when the journal is used.
    #[test]
    fn test_saved_filenames_refused_at_use_time_select_nothing() {
        let too_long = format!("{}.db", "a".repeat(231));
        assert_eq!(too_long.len(), 234);
        for (i, filename) in ["line\nbreak.db", too_long.as_str()]
            .into_iter()
            .enumerate()
        {
            let env = make_test_env(&format!("use_time_refused_{i}"));
            let dir = make_journal_dir(&env, "journal");
            let id = save_foreign_journal(&env, &dir, filename, true);

            assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);
            let (_, db_path, backups_dir) = startup_journal_paths(&env.app_dir, None);
            assert_eq!(
                (db_path, backups_dir),
                DiaryState::placeholder_paths(&env.app_dir)
            );
            assert_eq!(
                switch_journal_inner(id, &env.state).unwrap_err(),
                "Invalid journal filename"
            );
        }
    }

    #[test]
    fn test_add_journal_refuses_safety_folder() {
        let env = make_test_env("safety");
        let dir = env.app_dir.join("safety").join("other");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            add_journal_inner("test".into(), dir.display().to_string(), None, &env.app_dir)
                .unwrap_err(),
            "Path is a backup snapshot"
        );
    }

    #[test]
    fn test_removal_does_not_fall_back_to_an_invalid_saved_filename() {
        let env = make_test_env("remove_foreign");
        let dir = make_journal_dir(&env, "journal");
        let removed = add_journal_inner(
            "Removed".to_string(),
            dir.to_str().unwrap().to_string(),
            Some("removed.db".to_string()),
            &env.app_dir,
        )
        .unwrap();
        let mut journals = config::load_journals(&env.app_dir);
        journals.push(JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "foreignjournal01".to_string(),
            name: "Foreign".to_string(),
            path: dir.to_str().unwrap().to_string(),
            auto_key: None,
            db_filename: Some("..\\outside.db".to_string()),
            require_all_auth: None,
        });
        config::save_journals(&env.app_dir, &journals, &removed.id).unwrap();
        remove_journal_inner(removed.id, &env.state).unwrap();

        let paths = env.state.paths().unwrap();
        assert_eq!(paths.db_path, DiaryState::placeholder_paths(&env.app_dir).0);
        assert!(paths.journal_id.is_none());
        assert_ne!(paths.journal_key, "unregistered");
        assert_eq!(
            paths.safety_backups,
            env.app_dir
                .join("safety")
                .join(super::super::NO_ACTIVE_JOURNAL)
        );
        assert_eq!(
            config::load_active_journal_id(&env.app_dir).as_deref(),
            Some("")
        );
    }

    /// Removal leaves an empty active id when the only remaining journal is unusable here.
    /// After a restart, the frontend must get no active journal (so it shows the picker), and
    /// the backend must refuse to create or open a database at the startup placeholder.
    #[test]
    fn test_restart_after_removal_to_an_unusable_journal_selects_nothing() {
        let env = make_test_env("restart_foreign");
        let dir = make_journal_dir(&env, "journal");
        let removed = add_journal_inner(
            "Removed".to_string(),
            dir.to_str().unwrap().to_string(),
            Some("removed.db".to_string()),
            &env.app_dir,
        )
        .unwrap();
        let mut journals = config::load_journals(&env.app_dir);
        journals.push(JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "foreignjournal01".to_string(),
            name: "Foreign".to_string(),
            path: dir.to_str().unwrap().to_string(),
            auto_key: None,
            db_filename: Some("..\\outside.db".to_string()),
            require_all_auth: None,
        });
        config::save_journals(&env.app_dir, &journals, &removed.id).unwrap();
        remove_journal_inner(removed.id, &env.state).unwrap();
        assert_eq!(
            config::load_active_journal_id(&env.app_dir).as_deref(),
            Some("")
        );

        // Restart.
        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);
        let (_, db_path, backups_dir) = startup_journal_paths(&env.app_dir, None);
        assert_eq!(
            (db_path.clone(), backups_dir.clone()),
            DiaryState::placeholder_paths(&env.app_dir)
        );
        let state = DiaryState::new(db_path.clone(), backups_dir, env.app_dir.clone());

        assert_eq!(
            state.ensure_journal_selected(&db_path).unwrap_err(),
            "No journal selected"
        );
        assert_eq!(
            super::super::perform_unlock(
                super::super::UnlockMode::Password("pw".to_string()),
                &state
            )
            .unwrap_err(),
            "No journal selected"
        );
        assert!(
            !db_path.exists(),
            "nothing may be written to the placeholder"
        );
    }

    /// The folder of an unplugged drive must not turn into the app data folder: another file
    /// would then open, or a new journal would be made, under the name of the saved journal.
    #[test]
    fn test_startup_keeps_the_path_of_a_journal_whose_folder_is_missing() {
        let env = make_test_env("startup_unreachable");
        let dir = make_journal_dir(&env, "drive");
        let entry = add_journal_inner(
            "Drive".into(),
            dir.to_string_lossy().into_owned(),
            Some("notes.db".into()),
            &env.app_dir,
        )
        .unwrap();
        switch_journal_inner(entry.id, &env.state).unwrap();
        fs::remove_dir_all(&dir).unwrap();

        let (selected, db_path, _) = startup_journal_paths(&env.app_dir, None);

        assert_eq!(selected, dir);
        assert_eq!(db_path, dir.join("notes.db"));
        assert!(!dir.exists(), "startup must not create the folder");
    }

    #[test]
    fn test_startup_keeps_the_missing_folder_of_a_single_diary_config() {
        let env = make_test_env("startup_legacy_unreachable");
        let dir = env.app_dir.join("unplugged");
        let config = serde_json::json!({ "diary_dir": dir });
        fs::create_dir_all(&env.app_dir).unwrap();
        fs::write(env.app_dir.join("config.json"), config.to_string()).unwrap();

        let (selected, db_path, _) = startup_journal_paths(&env.app_dir, None);

        assert_eq!(selected, dir);
        assert_eq!(db_path, dir.join("diary.db"));
        assert!(!dir.exists(), "startup must not create the folder");
    }

    #[test]
    fn test_a_journal_with_a_missing_folder_can_be_removed() {
        let env = make_test_env("remove_unreachable");
        let dir = make_journal_dir(&env, "drive");
        let entry = add_journal_inner(
            "Drive".into(),
            dir.to_string_lossy().into_owned(),
            None,
            &env.app_dir,
        )
        .unwrap();
        switch_journal_inner(entry.id.clone(), &env.state).unwrap();
        fs::remove_dir_all(&dir).unwrap();

        remove_journal_inner(entry.id, &env.state).unwrap();

        assert!(config::load_journals(&env.app_dir).is_empty());
        assert!(!dir.exists());
    }

    /// The placeholder name must not collide with a legal journal: a journal registered in the
    /// app data folder under the placeholder's visible name can still be created and unlocked.
    #[test]
    fn test_journal_named_like_the_placeholder_can_be_created_and_unlocked() {
        let env = make_test_env("placeholder_name");
        let journal = add_journal_inner(
            "Look-alike".to_string(),
            env.app_dir.to_str().unwrap().to_string(),
            Some("no-active-journal".to_string()),
            &env.app_dir,
        )
        .unwrap();
        let journals = config::load_journals(&env.app_dir);
        config::save_journals(&env.app_dir, &journals, &journal.id).unwrap();

        assert_eq!(
            get_active_journal_id_inner(&env.app_dir).unwrap(),
            Some(journal.id)
        );
        let (_, db_path, backups_dir) = startup_journal_paths(&env.app_dir, None);
        assert_eq!(db_path, env.app_dir.join("no-active-journal"));
        let state = DiaryState::new(db_path.clone(), backups_dir, env.app_dir.clone());

        // Create: the guard that runs first in create_diary and create_diary_auto.
        state.ensure_journal_selected(&db_path).unwrap();
        crate::db::create_database(&db_path, "pw".to_string()).unwrap();

        super::super::perform_unlock(super::super::UnlockMode::Password("pw".to_string()), &state)
            .unwrap();
        assert!(state.db.lock().unwrap().is_some());
    }

    #[test]
    fn poisoned_selection_blocks_removal_before_lock_or_config_write() {
        let env = make_test_env("poisoned_selection");
        let dir = make_journal_dir(&env, "journal");
        let entry = add_journal_inner(
            "Active".into(),
            dir.to_string_lossy().into_owned(),
            None,
            &env.app_dir,
        )
        .unwrap();
        switch_journal_inner(entry.id.clone(), &env.state).unwrap();
        let config = env.app_dir.join("config.json");
        let before = fs::read(&config).unwrap();
        let paths = &env.state.paths;
        std::thread::scope(|scope| {
            assert!(scope
                .spawn(|| {
                    let _guard = paths.lock().unwrap();
                    panic!("poison the selection lock");
                })
                .join()
                .is_err());
        });
        let result = remove_registration(&entry.id, false, 0, &env.state, || {
            panic!("must not auto-lock")
        });
        assert_eq!(result.unwrap_err(), "Journal state lock failed");
        assert_eq!(
            remove_journal_inner(entry.id, &env.state).unwrap_err(),
            "Journal state lock failed"
        );
        assert!(fs::read(config).unwrap() == before);
    }

    #[test]
    fn removal_locks_the_active_journal_and_clears_the_selection() {
        let env = make_test_env("remove_active");
        let dir = make_journal_dir(&env, "journal");
        let entry = add_journal_inner(
            "Active".into(),
            dir.to_string_lossy().into_owned(),
            None,
            &env.app_dir,
        )
        .unwrap();
        switch_journal_inner(entry.id.clone(), &env.state).unwrap();
        assert_eq!(
            active_selection(&env.state).unwrap().as_ref(),
            Some(&entry.id)
        );
        let mut locked = false;
        assert!(!remove_registration(&entry.id, true, 0, &env.state, || {
            locked = true;
            Ok(())
        })
        .unwrap());
        assert!(locked);
        assert!(active_selection(&env.state).unwrap().is_none());
    }

    #[test]
    fn oversized_id_cannot_become_active_at_startup_or_after_removal() {
        let env = make_test_env("oversized_id");
        let dir = make_journal_dir(&env, "journal");
        let active = add_journal_inner(
            "Valid".into(),
            dir.to_str().unwrap().into(),
            None,
            &env.app_dir,
        )
        .unwrap();
        let mut journals = config::load_journals(&env.app_dir);
        let mut invalid = journals[0].clone();
        invalid.id = "a".repeat(100);
        invalid.db_filename = Some("other.db".into());
        journals.push(invalid);
        config::save_journals(&env.app_dir, &journals, &journals[1].id).unwrap();
        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);
        config::save_journals(&env.app_dir, &journals, &active.id).unwrap();
        remove_journal_inner(active.id, &env.state).unwrap();
        assert_eq!(
            env.state.paths().unwrap().db_path,
            DiaryState::placeholder_paths(&env.app_dir).0
        );
        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);
        assert_eq!(config::load_journals(&env.app_dir).len(), 1);
    }

    #[test]
    fn test_active_id_without_a_matching_journal_is_not_reported() {
        let env = make_test_env("active_missing");
        let dir = make_journal_dir(&env, "journal");
        add_journal_inner(
            "Real".to_string(),
            dir.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap();
        let journals = config::load_journals(&env.app_dir);

        config::save_journals(&env.app_dir, &journals, "").unwrap();
        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);

        config::save_journals(&env.app_dir, &journals, "no-such-journal").unwrap();
        assert_eq!(get_active_journal_id_inner(&env.app_dir).unwrap(), None);

        config::save_journals(&env.app_dir, &journals, &journals[0].id).unwrap();
        assert_eq!(
            get_active_journal_id_inner(&env.app_dir).unwrap(),
            Some(journals[0].id.clone())
        );
    }

    #[test]
    fn test_add_journal_keeps_a_double_space_unchanged() {
        let stored = register_and_read_back("add_double_space", "work  notes.db");

        assert_eq!(stored.as_deref(), Some("work  notes.db"));
    }

    /// `:` is a legal filename character on Linux and macOS.
    #[cfg(unix)]
    #[test]
    fn test_add_journal_keeps_a_colon_unchanged_on_unix() {
        let stored = register_and_read_back("add_colon", "work:notes.db");

        assert_eq!(stored.as_deref(), Some("work:notes.db"));
    }

    /// Windows cannot hold `:` in a filename, so the name is refused rather than altered.
    #[cfg(windows)]
    #[test]
    fn test_add_journal_rejects_a_colon_on_windows() {
        let env = make_test_env("add_colon_windows");
        let journal_dir = make_journal_dir(&env, "journal");

        let err = add_journal_inner(
            "Picked".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            Some("work:notes.db".to_string()),
            &env.app_dir,
        )
        .unwrap_err();

        assert_eq!(err, "Invalid journal filename");
    }

    #[test]
    fn test_rename_journal_inner() {
        let env = make_test_env("rename");
        let journal_dir = make_journal_dir(&env, "journal");

        let journal = add_journal_inner(
            "Original".to_string(),
            journal_dir.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap();

        rename_journal_inner(journal.id.clone(), "Renamed".to_string(), &env.app_dir).unwrap();

        let journals = config::load_journals(&env.app_dir);
        assert_eq!(journals[0].name, "Renamed");
    }

    #[test]
    fn test_switch_journal_updates_paths() {
        let env = make_test_env("switch");
        let dir_a = make_journal_dir(&env, "journal-a");
        let dir_b = make_journal_dir(&env, "journal-b");

        let ja = add_journal_inner(
            "A".to_string(),
            dir_a.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap();
        let jb = add_journal_inner(
            "B".to_string(),
            dir_b.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap();

        // Switch to B
        switch_journal_inner(jb.id.clone(), &env.state).unwrap();

        let db_path = env.state.paths.lock().unwrap().db_path.clone();
        assert_eq!(db_path, dir_b.join("diary.db"));

        let backups = env.state.paths.lock().unwrap().user_backups.clone();
        assert_eq!(backups, dir_b.join("backups").join("diary"));

        let active = config::load_active_journal_id(&env.app_dir);
        assert_eq!(active, Some(jb.id));

        let _ = ja;
    }

    #[test]
    fn removal_preserves_an_unrelated_selection_then_switches_to_the_remaining_journal() {
        let env = make_test_env("remove_multiple");
        let add = |name: &str| {
            let path = make_journal_dir(&env, name);
            add_journal_inner(
                name.into(),
                path.to_string_lossy().into_owned(),
                None,
                &env.app_dir,
            )
            .unwrap()
            .id
        };
        let first = add("first");
        let second = add("second");
        let third = add("third");
        switch_journal_inner(first.clone(), &env.state).unwrap();
        remove_journal_inner(third, &env.state).unwrap();
        assert_eq!(active_selection(&env.state).unwrap(), Some(first.clone()));
        remove_journal_inner(first, &env.state).unwrap();
        assert_eq!(active_selection(&env.state).unwrap(), Some(second.clone()));
        assert_eq!(env.state.paths().unwrap().journal_id, Some(second));
    }

    #[test]
    fn test_remove_only_journal_succeeds_leaving_empty_list() {
        let env = make_test_env("remove_only");
        let dir = make_journal_dir(&env, "journal");

        add_journal_inner(
            "Solo".to_string(),
            dir.to_str().unwrap().to_string(),
            None,
            &env.app_dir,
        )
        .unwrap();

        let journals = config::load_journals(&env.app_dir);
        let result = remove_journal_inner(journals[0].id.clone(), &env.state);
        assert!(result.is_ok(), "Removing last journal should succeed");

        let remaining = config::load_journals(&env.app_dir);
        assert!(
            remaining.is_empty(),
            "Journal list should be empty after removing last"
        );
    }

    #[test]
    fn startup_override_uses_only_the_test_directory() {
        let env = make_test_env("startup_override");
        let dir = make_journal_dir(&env, "isolated");
        std::fs::write(env.app_dir.join("config.json"), b"invalid").unwrap();
        let (selected, db, backups) = startup_journal_paths(&env.app_dir, Some(dir.clone()));
        assert_eq!(selected, dir);
        assert_eq!((db, backups), config::journal_db_paths(&dir, None).unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn switch_denied_read_preserves_config_selection_and_local_key_access() {
        use std::os::windows::fs::OpenOptionsExt;

        let env = make_test_env("switch_denied_read");
        let dir_a = make_journal_dir(&env, "local_a");
        let dir_b = make_journal_dir(&env, "pass_b");

        let key_bytes = [0x42u8; 32];
        let key_hex = hex::encode(key_bytes);
        let j_a = register_journal(
            "Local A".into(),
            dir_a.to_str().unwrap().into(),
            None,
            Some(key_hex),
            &env.app_dir,
        )
        .unwrap();
        let j_b = add_journal_inner(
            "Pass B".into(),
            dir_b.to_str().unwrap().into(),
            None,
            &env.app_dir,
        )
        .unwrap();

        // Create real encrypted databases + a verified backup of A.
        let db_a = dir_a.join("diary.db");
        let db_b = dir_b.join("diary.db");
        let backups_a = dir_a.join("backups").join("diary");
        let safety_a = env.app_dir.join("safety").join(&j_a.id);
        let safety_b = env.app_dir.join("safety").join(&j_b.id);
        {
            let conn_a = crate::db::create_database_auto(&db_a, &key_bytes).unwrap();
            let entry = crate::db::DiaryEntry {
                id: 0,
                date: "2026-12-27".into(),
                title: "A".into(),
                text: "<p>alpha-key</p>".into(),
                word_count: 1,
                date_created: "2026-12-27T00:00:00Z".into(),
                date_updated: "2026-12-27T00:00:00Z".into(),
                metadata: None,
                locked: false,
            };
            crate::db::insert_entry(&conn_a, &entry).unwrap();
            let ctx = crate::backup::BackupContext::fixture(&db_a, &backups_a, None);
            crate::backup::create_snapshot(&conn_a, &ctx, crate::backup::SnapshotTrigger::Manual)
                .unwrap();
        }
        {
            let conn_b = crate::db::create_database(&db_b, "secret-b".into()).unwrap();
            let entry = crate::db::DiaryEntry {
                id: 0,
                date: "2026-12-27".into(),
                title: "B".into(),
                text: "<p>bravo-pass</p>".into(),
                word_count: 1,
                date_created: "2026-12-27T00:00:00Z".into(),
                date_updated: "2026-12-27T00:00:00Z".into(),
                metadata: None,
                locked: false,
            };
            crate::db::insert_entry(&conn_b, &entry).unwrap();
        }

        switch_journal_inner(j_a.id.clone(), &env.state).unwrap();
        let cfg_path = env.app_dir.join("config.json");
        let before_bytes = std::fs::read(&cfg_path).unwrap();
        let before_paths = env.state.paths().unwrap();

        // Inject a Windows sharing violation (OS error 32) on config.json during switch.
        let lock_handle = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&cfg_path)
            .unwrap();
        let err = switch_journal_inner(j_b.id.clone(), &env.state).unwrap_err();
        assert!(err.contains("Could not read"), "unexpected err: {err}");
        // Verify the fault actually prevented reading config.json.
        assert_eq!(
            std::fs::read(&cfg_path).unwrap_err().raw_os_error(),
            Some(32)
        );
        drop(lock_handle);

        // Config bytes and in-memory selection must be completely unchanged.
        assert_eq!(std::fs::read(&cfg_path).unwrap(), before_bytes);
        assert_eq!(env.state.paths().unwrap(), before_paths);

        // Both journals and A's backup must still open and decrypt.
        let loaded_key = config::load_auto_key_for_db_path(&env.app_dir, &db_a)
            .unwrap()
            .expect("local key must survive");
        let reopened_a = crate::db::open_database_auto(&db_a, &loaded_key, &safety_a).unwrap();
        assert_eq!(
            crate::db::get_entries_by_date(&reopened_a, "2026-12-27").unwrap()[0].text,
            "<p>alpha-key</p>"
        );
        let reopened_b = crate::db::open_database(&db_b, "secret-b".into(), &safety_b).unwrap();
        assert_eq!(
            crate::db::get_entries_by_date(&reopened_b, "2026-12-27").unwrap()[0].text,
            "<p>bravo-pass</p>"
        );
        let snapshots = crate::backup::list_snapshots(&backups_a).unwrap();
        assert_eq!(snapshots.len(), 1);
        let snap_conn = crate::db::open_database_auto(
            backups_a.join(&snapshots[0].file_name),
            &loaded_key,
            &safety_a,
        )
        .unwrap();
        assert_eq!(
            crate::db::get_entries_by_date(&snap_conn, "2026-12-27").unwrap()[0].text,
            "<p>alpha-key</p>"
        );
    }

    #[test]
    fn external_store_lookup_failure_preserves_prior_selection() {
        let env = make_test_env("ext_lookup_fail");
        let dir = make_journal_dir(&env, "journal");
        let ext_dir = make_journal_dir(&env, "external_backups");
        let j = add_journal_inner(
            "Ext".into(),
            dir.to_str().unwrap().into(),
            None,
            &env.app_dir,
        )
        .unwrap();
        config::set_user_backups_dir(&env.app_dir, &j.id, Some(&ext_dir)).unwrap();
        switch_journal_inner(j.id.clone(), &env.state).unwrap();

        let prior = env.state.paths().unwrap();
        assert!(prior.external.is_some(), "external store must be active");

        // Corrupt config.json so JournalPaths::build fails its external-store lookup.
        std::fs::write(env.app_dir.join("config.json"), b"{ broken").unwrap();
        let err = env
            .state
            .select_paths(
                prior.db_path.clone(),
                prior.user_backups.clone(),
                Some(j.id.clone()),
            )
            .unwrap_err();
        assert!(err.contains("Could not read"), "unexpected err: {err}");

        // Prior external backup selection must survive untouched.
        assert_eq!(env.state.paths().unwrap(), prior);
    }
}
