use log::{info, warn};
use std::io::{Read, Write};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

use super::DiaryState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum MovePhase {
    StagedAndVerified,
    BackupsCopied,
    DestinationPublished,
    ConfigCommitted,
}

fn journal_filename(path: &std::path::Path) -> &str {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("diary.db")
}

// Compute the destination against the other registrations before staging any files.
fn move_destination(
    app_data_dir: &std::path::Path,
    current_db_path: &std::path::Path,
    new_dir_path: &std::path::Path,
) -> Result<(Vec<crate::config::JournalConfig>, Option<usize>, PathBuf), String> {
    let db_filename = journal_filename(current_db_path);
    let mut journals = crate::config::strict_journals(app_data_dir)?;
    let moving = journals.iter().position(|j| {
        crate::config::registered_paths(j).is_ok_and(|(db, _)| db == current_db_path)
    });
    let new_backups_dir = if let Some(i) = moving {
        let mut entry = journals.remove(i);
        entry.path = new_dir_path.to_string_lossy().into_owned();
        crate::config::assign_backup_folder(&mut entry, &journals, false)?;
        let (_, folder) = crate::config::registered_paths(&entry)?;
        journals.insert(i, entry);
        folder
    } else {
        crate::config::journal_db_paths(new_dir_path, Some(db_filename))?.1
    };

    Ok((journals, moving, new_backups_dir))
}

/// Stages a verified, fsynced private copy of `current_db_path` next to `new_db_path`.
///
/// Uses fallible metadata checks so an inaccessible source is never mistaken for a new
/// journal, and allocates a unique private staging file so unrelated sibling files (such as
/// a pre-existing `*.staging` sentinel) can never be clobbered.
fn stage_database(
    current_db_path: &std::path::Path,
    new_db_path: &std::path::Path,
) -> Result<Option<(PathBuf, String)>, String> {
    match std::fs::symlink_metadata(current_db_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Distinguish an intentionally new journal (reachable parent, absent file) from
            // an unreachable/disconnected parent directory.
            if !current_db_path
                .parent()
                .is_some_and(std::path::Path::is_dir)
            {
                return Err("Journal location is not reachable".to_string());
            }
            return Ok(None);
        }
        Err(e) => return Err(format!("Failed to inspect journal file: {e}")),
        Ok(meta) if !meta.is_file() => {
            return Err("Journal path is not a regular file".to_string());
        }
        Ok(_) => {}
    }

    match std::fs::symlink_metadata(new_db_path) {
        Ok(_) => {
            return Err("A journal file already exists at the chosen location. \
                 Move or remove it first, then try again."
                .to_string());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Failed to inspect destination path: {e}")),
    }

    let source_sha = crate::fs_publish::sha256_file_hex(current_db_path)?;
    let (staged_db_path, mut staged_file) =
        crate::fs_publish::create_private_staging_file(new_db_path, "move")?;

    let copy_result = (|| -> Result<(), String> {
        let mut src = std::fs::File::open(current_db_path)
            .map_err(|e| format!("Failed to read journal file: {e}"))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = src
                .read(&mut buf)
                .map_err(|e| format!("Failed to read journal file: {e}"))?;
            if n == 0 {
                break;
            }
            staged_file
                .write_all(&buf[..n])
                .map_err(|e| format!("Failed to copy journal file: {e}"))?;
        }
        staged_file
            .sync_all()
            .map_err(|e| format!("Failed to sync staged journal file: {e}"))?;
        Ok(())
    })();
    drop(staged_file);
    if let Err(e) = copy_result {
        let _ = std::fs::remove_file(&staged_db_path);
        return Err(e);
    }

    let staged_sha = match crate::fs_publish::sha256_file_hex(&staged_db_path) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&staged_db_path);
            return Err(e);
        }
    };
    if staged_sha != source_sha {
        let _ = std::fs::remove_file(&staged_db_path);
        return Err(
            "Copy of the journal file failed integrity verification — the journal was not moved"
                .to_string(),
        );
    }

    Ok(Some((staged_db_path, source_sha)))
}

/// Reconciles any interrupted journal move recorded in `config.json`.
///
/// Only removes the original file when the new destination file exists with the proven
/// matching SHA-256 AND the original file still matches that same SHA-256. Ambiguous
/// duplicates (differing bytes) are retained rather than deleted.
fn is_dir_reachable(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(path).is_ok()
}

fn rollback_absent_move_destination(
    app_data_dir: &std::path::Path,
    journal_id: &str,
    pending: &crate::config::PendingJournalMove,
    new_db: &std::path::Path,
    old_db: &std::path::Path,
) -> Result<bool, String> {
    let Some(new_parent) = new_db.parent() else {
        return Ok(false);
    };
    if !is_dir_reachable(new_parent) {
        return Ok(false);
    }
    let Some(expected_sha) = &pending.source_sha256 else {
        return Ok(false);
    };
    let old_matches = old_db.is_file()
        && crate::fs_publish::sha256_file_hex(old_db).is_ok_and(|h| h == *expected_sha);
    let Some(old_dir) = old_matches
        .then(|| old_db.parent().and_then(|p| p.to_str()))
        .flatten()
    else {
        return Ok(false);
    };
    crate::config::rollback_journal_move(app_data_dir, journal_id, &pending.move_id, old_dir)?;
    Ok(true)
}

fn finish_present_move_destination(
    app_data_dir: &std::path::Path,
    journal_id: &str,
    pending: &crate::config::PendingJournalMove,
    new_db: &std::path::Path,
    old_db: &std::path::Path,
) -> Result<(), String> {
    if let Some(expected_sha) = &pending.source_sha256 {
        let dest_matches =
            crate::fs_publish::sha256_file_hex(new_db).is_ok_and(|h| h == *expected_sha);
        if old_db.is_file() {
            if dest_matches
                && crate::fs_publish::sha256_file_hex(old_db).is_ok_and(|h| h == *expected_sha)
            {
                let _ = std::fs::remove_file(old_db);
            } else {
                warn!("Retaining ambiguous duplicate at old journal location during move recovery");
            }
        }
    }
    if pending.move_backups {
        crate::backup::retire_old_backups(
            &PathBuf::from(&pending.old_backups_dir),
            &PathBuf::from(&pending.new_backups_dir),
        );
    }
    crate::config::finish_journal_move(app_data_dir, journal_id, &pending.move_id)
}

/// Reconciles an interrupted journal directory move on restart.
///
/// Returns `Ok(true)` if registration was rolled back to the original location (because
/// the destination file was absent while the original was intact), `Ok(false)` otherwise.
/// Never rolls back a committed move when the destination exists (even if the user has
/// already edited the destination since the move committed).
pub(crate) fn reconcile_pending_journal_move(
    app_data_dir: &std::path::Path,
    journal_id: &str,
) -> Result<bool, String> {
    let Some(pending) = crate::config::pending_journal_move(app_data_dir, journal_id)? else {
        return Ok(false);
    };
    let new_db = PathBuf::from(&pending.new_db_path);
    let old_db = PathBuf::from(&pending.old_db_path);

    match std::fs::symlink_metadata(&new_db) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            rollback_absent_move_destination(app_data_dir, journal_id, &pending, &new_db, &old_db)
        }
        Ok(meta) if meta.is_file() => {
            finish_present_move_destination(app_data_dir, journal_id, &pending, &new_db, &old_db)?;
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn change_diary_directory_inner(
    new_dir_path: PathBuf,
    paths: &mut super::JournalPaths,
    app_data_dir: &std::path::Path,
    move_backups: bool,
) -> Result<(), String> {
    change_diary_directory_inner_with_hook(new_dir_path, paths, app_data_dir, move_backups, |_| {})
}

fn change_diary_directory_inner_with_hook(
    new_dir_path: PathBuf,
    paths: &mut super::JournalPaths,
    app_data_dir: &std::path::Path,
    move_backups: bool,
    mut on_phase: impl FnMut(MovePhase),
) -> Result<(), String> {
    if !new_dir_path.is_dir() {
        return Err("Selected directory does not exist".to_string());
    }

    let current_db_path = paths.db_path.clone();
    let db_filename = journal_filename(&current_db_path);
    let new_db_path = new_dir_path.join(db_filename);
    // Same-directory no-op check using canonicalize when possible
    let cur_dir = current_db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let canon_cur = std::fs::canonicalize(&cur_dir).unwrap_or(cur_dir);
    let canon_new = std::fs::canonicalize(&new_dir_path).unwrap_or(new_dir_path.clone());
    if canon_cur == canon_new {
        return Ok(());
    }

    let (journals, moving, new_backups_dir) =
        move_destination(app_data_dir, &current_db_path, &new_dir_path)?;

    // Respect external backup store ownership: backups in a user-selected external folder
    // never move with the journal directory.
    let effective_move_backups = move_backups && paths.external.is_none();

    // 1. Stage and verify the database copy privately on the destination volume.
    let staged = stage_database(&current_db_path, &new_db_path)?;
    on_phase(MovePhase::StagedAndVerified);

    // 2. Copy (do not delete!) user backups to the destination before publishing config.
    let backups_copied = if effective_move_backups {
        match crate::backup::copy_backups_for_move(&paths.user_backups, &new_backups_dir) {
            Ok(copied) => copied,
            Err(e) => {
                if let Some((ref path, _)) = staged {
                    let _ = std::fs::remove_file(path);
                }
                return Err(e);
            }
        }
    } else {
        false
    };
    on_phase(MovePhase::BackupsCopied);

    // 3. Publish the staged database to new_db_path without replacing any late arrival.
    let (source_sha256, published_dest_id) = if let Some((staged_db_path, sha)) = staged {
        match crate::fs_publish::publish_file_no_replace(&staged_db_path, &new_db_path) {
            Ok(()) => {
                let dest_id = crate::fs_publish::file_identity(&new_db_path).ok();
                (Some(sha), dest_id)
            }
            Err(crate::fs_publish::PublishError::AlreadyExists) => {
                let _ = std::fs::remove_file(&staged_db_path);
                return Err("A journal file already exists at the chosen location. \
                     Move or remove it first, then try again."
                    .to_string());
            }
            Err(e) => {
                let _ = std::fs::remove_file(&staged_db_path);
                return Err(format!("Failed to move journal file to destination: {e}"));
            }
        }
    } else {
        (None, None)
    };
    on_phase(MovePhase::DestinationPublished);

    // Proves `new_db_path` still refers to the exact file and bytes we published.
    let destination_still_ours = |expected_sha: &str| -> bool {
        let id_ok = match published_dest_id {
            Some(expected_id) => {
                crate::fs_publish::file_identity(&new_db_path).is_ok_and(|id| id == expected_id)
            }
            None => false,
        };
        id_ok
            && crate::fs_publish::sha256_file_hex(&new_db_path)
                .is_ok_and(|actual| actual == expected_sha)
    };

    // 4. Durably update registration (and persist PendingJournalMove) BEFORE retiring originals.
    let move_id = crate::config::generate_journal_id();
    let committed_journal_id = commit_move_registration(
        app_data_dir,
        &journals,
        moving,
        &move_id,
        &current_db_path,
        &new_dir_path,
        &new_db_path,
        &paths.user_backups,
        &new_backups_dir,
        backups_copied,
        source_sha256.as_deref(),
        &destination_still_ours,
    )?;
    on_phase(MovePhase::ConfigCommitted);

    // 5. Retire originals only after config durably points to the new location AND the
    // published destination is re-verified immediately before removing the original.
    retire_move_originals(
        app_data_dir,
        committed_journal_id.as_deref(),
        &move_id,
        &current_db_path,
        &paths.user_backups,
        &new_backups_dir,
        backups_copied,
        source_sha256.as_deref(),
        &destination_still_ours,
    )?;

    paths.db_path = new_db_path;
    paths.user_backups = new_backups_dir;
    Ok(())
}

// Internal phase helper extracted from change_diary_directory_inner_with_hook to keep CRAP bounded.
#[allow(clippy::too_many_arguments)]
fn commit_move_registration(
    app_data_dir: &std::path::Path,
    journals: &[crate::config::JournalConfig],
    moving: Option<usize>,
    move_id: &str,
    current_db_path: &std::path::Path,
    new_dir_path: &std::path::Path,
    new_db_path: &std::path::Path,
    old_backups_dir: &std::path::Path,
    new_backups_dir: &std::path::Path,
    backups_copied: bool,
    source_sha256: Option<&str>,
    destination_still_ours: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let rollback_dest = || {
        if let Some(expected_sha) = source_sha256 {
            if destination_still_ours(expected_sha) {
                let _ = std::fs::remove_file(new_db_path);
            } else {
                warn!("Skipping rollback deletion of moved destination because it changed concurrently");
            }
        }
    };
    if let Some(i) = moving {
        let moved_id = journals[i].id.clone();
        let new_path_str = new_dir_path.to_string_lossy().into_owned();
        let backups_folder = journals[i].backups_folder.clone();
        let pending = crate::config::PendingJournalMove {
            journal_id: moved_id.clone(),
            move_id: move_id.to_string(),
            old_db_path: current_db_path.to_string_lossy().into_owned(),
            new_db_path: new_db_path.to_string_lossy().into_owned(),
            old_backups_dir: old_backups_dir.to_string_lossy().into_owned(),
            new_backups_dir: new_backups_dir.to_string_lossy().into_owned(),
            move_backups: backups_copied,
            source_sha256: source_sha256.map(str::to_string),
        };
        if let Err(e) = crate::config::commit_journal_move(
            app_data_dir,
            &moved_id,
            &new_path_str,
            backups_folder,
            pending,
        ) {
            rollback_dest();
            return Err(e);
        }
        Ok(Some(moved_id))
    } else {
        if let Err(e) = crate::config::save_diary_dir(app_data_dir, new_dir_path) {
            rollback_dest();
            return Err(e);
        }
        Ok(None)
    }
}

// Internal phase helper extracted from change_diary_directory_inner_with_hook to keep CRAP bounded.
#[allow(clippy::too_many_arguments)]
fn retire_move_originals(
    app_data_dir: &std::path::Path,
    committed_journal_id: Option<&str>,
    move_id: &str,
    current_db_path: &std::path::Path,
    old_backups_dir: &std::path::Path,
    new_backups_dir: &std::path::Path,
    backups_copied: bool,
    source_sha256: Option<&str>,
    destination_still_ours: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let mut retirement_complete = true;
    if let Some(expected_sha) = source_sha256 {
        if !destination_still_ours(expected_sha) {
            warn!("Published destination changed before original retirement; preserving original file and backups");
            if crate::fs_publish::sha256_file_hex(current_db_path).is_ok_and(|h| h == expected_sha)
            {
                if let (Some(moved_id), Some(old_dir)) = (
                    committed_journal_id,
                    current_db_path.parent().and_then(|p| p.to_str()),
                ) {
                    crate::config::rollback_journal_move(app_data_dir, moved_id, move_id, old_dir)?;
                }
            }
            return Err(
                "Moved journal destination changed before completion; original journal and \
                 backups were preserved"
                    .to_string(),
            );
        }
        if crate::fs_publish::sha256_file_hex(current_db_path).is_ok_and(|h| h == expected_sha) {
            if let Err(e) = std::fs::remove_file(current_db_path) {
                retirement_complete = false;
                warn!("Journal moved to new location, but original file could not be removed: {e}");
            }
        } else {
            retirement_complete = false;
            warn!("Original journal file changed during move; retaining duplicate for safety");
        }
    }
    if backups_copied {
        crate::backup::retire_old_backups(old_backups_dir, new_backups_dir);
    }
    if retirement_complete {
        if let Some(moved_id) = committed_journal_id {
            let _ = crate::config::finish_journal_move(app_data_dir, moved_id, move_id);
        }
    }
    Ok(())
}

/// Locking waits for file release and can race a journal switch. Check the
/// whole selection again under backup_ops before changing any files.
fn lock_for_move<'a>(
    state: &'a DiaryState,
    paths: &super::JournalPaths,
) -> Result<(bool, std::sync::MutexGuard<'a, ()>), (bool, String)> {
    crate::commands::backup_triggers::snapshot_before_destructive(state, "change_diary_directory");

    // Auto-lock: close the DB connection before moving the file.
    // Safe on all platforms — SQLite holds a file lock while open. `AwaitFileRelease`
    // because the lock-time snapshot runs on a background thread that keeps the file open;
    // moving it out from under that handle fails on Windows.
    let did_lock = super::lock_diary_inner_with(state, super::LockCompletion::AwaitFileRelease)
        .map_err(|e| (false, e))?;
    if did_lock {
        info!("Journal auto-locked for directory change");
    }

    let ops = state
        .backup_ops
        .lock()
        .map_err(|_| (did_lock, "Journal state lock failed".to_string()))?;
    if &state.paths().map_err(|e| (did_lock, e))? != paths {
        return Err((did_lock, "Journal selection changed".into()));
    }
    Ok((did_lock, ops))
}

/// Auto-lock and move without emitting events. Test helper that captures the current session.
#[cfg(test)]
pub(crate) fn change_diary_directory_with_auto_lock_inner(
    new_dir: &str,
    state: &DiaryState,
    move_backups: bool,
) -> Result<(), String> {
    let sess = state
        .db
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.session_id().to_string());
    move_for_target(new_dir, state, move_backups, sess.as_deref(), None, None).1
}

/// Moves the journal bound to an optional confirmed UI identity (`session`, `journal_id`, `db_path`),
/// returning `(did_lock, result)` so the command emits `diary-locked` if and only if a session
/// was closed.
pub(crate) fn move_for_target(
    new_dir: &str,
    state: &DiaryState,
    move_backups: bool,
    expected_session: Option<&str>,
    expected_journal_id: Option<&str>,
    expected_db_path: Option<&str>,
) -> (bool, Result<(), String>) {
    // Refuse mismatched registration/path before closing jobs or touching files.
    let initial_paths = match state.paths() {
        Ok(p) => p,
        Err(e) => return (false, Err(e)),
    };
    if expected_journal_id.is_some_and(|id| initial_paths.journal_id.as_deref() != Some(id))
        || expected_db_path.is_some_and(|p| initial_paths.db_path != std::path::Path::new(p))
    {
        return (false, Err("Journal selection changed".into()));
    }
    if let Err(e) = super::validate_destination(
        &state.app_data_dir,
        new_dir,
        Some(journal_filename(&initial_paths.db_path)),
    ) {
        return (false, Err(e));
    }

    // Hold selection-transition guard + close job admission before locking or publishing paths.
    let _sel_tx = state.begin_selection_transition();
    let _no_jobs = state.jobs.close();

    let (did_lock, _ops, mut paths) = if let Some(sess_str) = expected_session {
        let sess_id = match super::parse_confirmed_session(sess_str) {
            Ok(id) => id,
            Err(e) => return (false, Err(e)),
        };
        let target = match super::validate_confirmed_unlocked_target(
            state,
            sess_id,
            expected_journal_id,
            expected_db_path,
        ) {
            Ok(t) => t,
            Err(e) => return (false, Err(e)),
        };
        match super::lock_and_revalidate_target(
            state,
            &target,
            "change_diary_directory",
            || {},
            || {},
        ) {
            Ok((locked, ops)) => (locked, ops, target.paths),
            Err((locked, e)) => return (locked, Err(e)),
        }
    } else {
        // Without a confirmed session, only legitimate pre-creation directory selection
        // (locked journal whose database file does not exist yet) is permitted.
        let is_unlocked = state.db.lock().map(|g| g.is_some()).unwrap_or(true);
        let db_exists = !matches!(
            std::fs::symlink_metadata(&initial_paths.db_path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        );
        if is_unlocked || db_exists {
            return (
                false,
                Err(
                    "Journal session confirmation is required to move an existing journal"
                        .to_string(),
                ),
            );
        }
        match lock_for_move(state, &initial_paths) {
            Ok((locked, ops)) => (locked, ops, initial_paths),
            Err((locked, e)) => return (locked, Err(e)),
        }
    };

    let result = (|| -> Result<(), String> {
        change_diary_directory_inner(
            PathBuf::from(new_dir),
            &mut paths,
            &state.app_data_dir,
            move_backups,
        )?;
        state.publish(paths)?;
        info!("Journal directory changed");
        Ok(())
    })();
    (did_lock, result)
}

/// Changes the directory where the diary file is stored.
#[tauri::command]
pub async fn change_diary_directory(
    new_dir: String,
    move_backups: bool,
    session: Option<String>,
    journal_id: Option<String>,
    db_path: Option<String>,
    app: AppHandle,
) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        let (was_unlocked, result) = move_for_target(
            &new_dir,
            &state,
            move_backups,
            session.as_deref(),
            journal_id.as_deref(),
            db_path.as_deref(),
        );
        // Emit regardless of move outcome — the DB is already locked at this point if was_unlocked.
        if was_unlocked {
            super::emit_diary_locked(app, "directory change");
        }
        result
    })
    .await
}

/// Moves the journal and returns whether it was open before. Test helper for `jobs.rs`.
#[cfg(test)]
pub(crate) fn move_from_open_journal(
    new_dir: &str,
    state: &DiaryState,
    move_backups: bool,
    expected_session: Option<&str>,
) -> (bool, Result<(), String>) {
    move_for_target(new_dir, state, move_backups, expected_session, None, None)
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::super::JournalPaths;
    use super::*;

    fn test_paths(db: PathBuf, backups: PathBuf) -> JournalPaths {
        let app = db.parent().unwrap().join("app-data");
        JournalPaths::build(&app, db, backups, None).unwrap()
    }

    #[test]
    fn registered_move_preserves_identity_and_uses_the_saved_destination() {
        let (_fixture, state, db, _) = super::super::test_helpers::make_state("registered_move");
        let app = &state.app_data_dir;
        std::fs::create_dir_all(app).unwrap();
        let conn = crate::db::create_database(&db, "pw".into()).unwrap();
        crate::config::save_diary_dir(app, db.parent().unwrap()).unwrap();
        let original = crate::config::load_journals(app).remove(0);
        let (_, user) = crate::config::registered_paths(&original).unwrap();
        state
            .select_paths(db.clone(), user, Some(original.id.clone()))
            .unwrap();
        let (_, sel_gen, trans) = state.paths_with_gen().unwrap();
        state
            .install_opened_connection(conn, &db, sel_gen, trans, None)
            .unwrap();
        let before = state.paths().unwrap();
        let dst = tempfile::tempdir().unwrap();
        change_diary_directory_with_auto_lock_inner(dst.path().to_str().unwrap(), &state, false)
            .unwrap();
        let saved = crate::config::strict_journals(app).unwrap().remove(0);
        let after = state.paths().unwrap();
        assert_eq!(saved.id, original.id);
        assert_eq!(after.safety_backups, before.safety_backups);
        assert_eq!(after.db_path, dst.path().join("diary.db"));
        assert_eq!(
            (after.db_path, after.user_backups),
            crate::config::registered_paths(&saved).unwrap()
        );
    }

    #[test]
    fn move_rejects_replaced_selection_even_at_the_same_database_path() {
        let (_fixture, state, db, user) =
            super::super::test_helpers::make_state("replaced_selection");
        let original = state.paths().unwrap();
        state.select_paths(db, user, Some("other".into())).unwrap();
        assert_eq!(
            lock_for_move(&state, &original).unwrap_err().1,
            "Journal selection changed"
        );
    }

    #[test]
    fn test_change_diary_directory_same_dir_is_noop() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        std::fs::write(&db_path, b"fake db").unwrap();

        let mut paths = test_paths(db_path.clone(), dir.path().join("backups"));
        let cfg_dir = dir.path().to_path_buf();

        let result =
            change_diary_directory_inner(dir.path().to_path_buf(), &mut paths, &cfg_dir, false);
        assert!(result.is_ok());
        assert!(db_path.exists());
    }

    /// Moving a journal reaches the same folder chooser as creating one, so it can reach the
    /// same document-portal handle. The refusal must happen before the file is touched — a
    /// journal relocated into a per-grant path is unreachable once the grant lapses.
    #[test]
    fn test_change_diary_directory_refuses_a_portal_destination_without_moving() {
        let src = tempfile::tempdir().unwrap();
        let app = tempfile::tempdir().unwrap();
        let db_path = src.path().join("diary.db");
        std::fs::write(&db_path, b"fake db").unwrap();

        let state = DiaryState::new(
            db_path.clone(),
            src.path().join("backups").join("diary"),
            app.path().to_path_buf(),
        );

        let result =
            change_diary_directory_with_auto_lock_inner("/run/user/1000/doc/abc123", &state, false);

        let err = result.unwrap_err();
        assert!(err.contains("sandbox"), "unexpected error: {err}");
        assert!(
            db_path.exists(),
            "the journal must not be moved when the destination is refused"
        );
        assert_eq!(
            state.paths.lock().unwrap().db_path,
            db_path,
            "state must still point at the original location"
        );
    }

    #[test]
    fn test_change_diary_directory_moves_file() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        std::fs::write(&src_db, b"fake db content").unwrap();

        let mut paths = test_paths(src_db.clone(), src.path().join("backups"));

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), false);
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);
        assert!(!src_db.exists(), "Source file should be removed");
        assert!(
            dst.path().join("diary.db").exists(),
            "Destination file should exist"
        );
    }

    #[test]
    fn test_change_diary_directory_both_have_diary_returns_err() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        std::fs::write(src.path().join("diary.db"), b"src db").unwrap();
        std::fs::write(dst.path().join("diary.db"), b"dst db").unwrap();

        let mut paths = test_paths(src.path().join("diary.db"), src.path().join("backups"));

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), false);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("already exists"));
    }

    #[test]
    fn test_change_diary_directory_no_diary_yet_updates_path() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        // Reachable source folder with no diary.db yet (fresh install scenario)
        let absent_db = src.path().join("diary.db");
        let mut paths = test_paths(absent_db, src.path().join("backups").join("diary"));

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), false);
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);
        assert_eq!(paths.db_path, dst.path().join("diary.db"));
    }

    #[test]
    fn test_change_diary_directory_auto_locks_and_moves_file() {
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();

        let state = DiaryState::new(
            src_db.clone(),
            src.path().join("backups"),
            cfg.path().to_path_buf(),
        );
        *state.db.lock().unwrap() = Some(db);
        assert!(state.db.lock().unwrap().is_some(), "should start unlocked");

        let result = change_diary_directory_with_auto_lock_inner(
            dst.path().to_str().unwrap(),
            &state,
            false,
        );
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);

        assert!(
            state.db.lock().unwrap().is_none(),
            "DB should be locked after move"
        );
        assert!(!src_db.exists(), "source file should be gone");
        assert!(
            dst.path().join("diary.db").exists(),
            "file should be at destination"
        );
    }

    #[test]
    fn test_change_directory_moves_backups_when_requested() {
        use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let src_backups = src.path().join("backups").join("diary");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();

        create_snapshot(
            &db,
            &BackupContext::fixture(&src_db, &src_backups, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();
        let seeded_file_name = list_snapshots(&src_backups).unwrap()[0].file_name.clone();

        let state = DiaryState::new(
            src_db.clone(),
            src_backups.clone(),
            cfg.path().to_path_buf(),
        );
        *state.db.lock().unwrap() = Some(db);

        // `change_diary_directory_with_auto_lock_inner` also takes its own `Destructive`
        // snapshot into the old directory before locking, so the relocated set has that one
        // plus the seeded snapshot above — both must survive the move.
        let result =
            change_diary_directory_with_auto_lock_inner(dst.path().to_str().unwrap(), &state, true);
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);

        assert!(
            !src_backups.exists(),
            "the old backups directory must be gone once the move is requested and succeeds"
        );

        let new_backups_dir = dst.path().join("backups").join("diary");
        assert_eq!(state.paths.lock().unwrap().user_backups, new_backups_dir);

        let after = list_snapshots(&new_backups_dir).unwrap();
        assert_eq!(after.len(), 1);
        let safety = list_snapshots(&state.paths().unwrap().safety_backups).unwrap();
        assert_eq!(safety.len(), 1);
        assert!(matches!(safety[0].trigger, SnapshotTrigger::Destructive(_)));
        let seeded = after
            .iter()
            .find(|s| s.file_name == seeded_file_name)
            .expect("the seeded snapshot must be present at the new location");
        assert_eq!(
            seeded.trigger,
            SnapshotTrigger::Manual,
            "the trigger must be preserved, not downgraded to Adopted by the move"
        );
        assert!(
            seeded.verified,
            "the verified flag must be preserved by the move"
        );
    }

    #[test]
    fn test_change_directory_leaves_backups_behind_when_declined() {
        use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let src_backups = src.path().join("backups").join("diary");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();

        create_snapshot(
            &db,
            &BackupContext::fixture(&src_db, &src_backups, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();

        let state = DiaryState::new(
            src_db.clone(),
            src_backups.clone(),
            cfg.path().to_path_buf(),
        );
        *state.db.lock().unwrap() = Some(db);

        let result = change_diary_directory_with_auto_lock_inner(
            dst.path().to_str().unwrap(),
            &state,
            false,
        );
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);

        assert!(
            src_backups.exists(),
            "declining the move must leave the old backups directory untouched"
        );
        assert!(
            !list_snapshots(&src_backups).unwrap().is_empty(),
            "the old snapshots must remain in place when the move is declined"
        );

        let new_backups_dir = dst.path().join("backups").join("diary");
        assert_eq!(state.paths.lock().unwrap().user_backups, new_backups_dir);
        assert!(
            list_snapshots(&new_backups_dir).unwrap().is_empty(),
            "the new location must start with no backups when the user declined the move"
        );
    }

    #[test]
    fn test_change_directory_does_not_relocate_backups_when_the_destination_already_has_a_diary() {
        // Regression guard: `relocate_backups` permanently deletes the source directory on
        // success, so the destination-collision check must run *before* it — otherwise a
        // doomed move still strands the relocated backups in the colliding folder and leaves
        // the user backup path pointed at a directory that no longer exists.
        use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let src_backups = src.path().join("backups").join("diary");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();
        create_snapshot(
            &db,
            &BackupContext::fixture(&src_db, &src_backups, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();
        drop(db);

        // A diary already sits at the destination — the collision this test exists for.
        std::fs::write(dst.path().join("diary.db"), b"someone else's journal").unwrap();

        let mut paths = test_paths(src_db.clone(), src_backups.clone());

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), true);

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("already exists"));
        assert!(
            src_backups.exists(),
            "backups must not be relocated when the overall move is refused"
        );
        assert_eq!(
            list_snapshots(&src_backups).unwrap().len(),
            1,
            "the source snapshot must remain intact"
        );
        assert_eq!(
            paths.user_backups, src_backups,
            "state must still point at the original backups directory"
        );
    }

    #[test]
    fn test_change_diary_directory_leaves_everything_untouched_when_the_staged_db_copy_fails() {
        use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let src_backups = src.path().join("backups").join("diary");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();
        create_snapshot(
            &db,
            &BackupContext::fixture(&src_db, &src_backups, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();
        drop(db);

        // Occupy the destination database path with a directory so staging fails before any
        // backup relocation or config mutation occurs.
        std::fs::create_dir_all(dst.path().join("diary.db")).unwrap();

        let mut paths = test_paths(src_db.clone(), src_backups.clone());

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), true);

        assert!(result.is_err(), "Expected Err, got: {:?}", result);
        assert!(
            src_db.exists(),
            "the old journal file must be untouched when the staged copy fails"
        );
        assert!(
            src_backups.exists(),
            "the old backups directory must be untouched when the staged copy fails"
        );
        assert_eq!(
            list_snapshots(&src_backups).unwrap().len(),
            1,
            "the source snapshot must remain intact"
        );
        assert_eq!(
            paths.db_path, src_db,
            "state must still point at the original journal path"
        );
        assert_eq!(
            paths.user_backups, src_backups,
            "state must still point at the original backups directory"
        );
    }

    #[test]
    fn test_change_diary_directory_leaves_the_old_db_and_backups_untouched_when_relocation_fails_after_staging(
    ) {
        use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
        use crate::db::create_database;

        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        let src_db = src.path().join("diary.db");
        let src_backups = src.path().join("backups").join("diary");
        let db = create_database(src_db.to_str().unwrap(), "test".to_string()).unwrap();
        create_snapshot(
            &db,
            &BackupContext::fixture(&src_db, &src_backups, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();
        drop(db);

        // A regular file occupying the path `new_backups_dir`'s ancestor needs to be makes
        // `relocate_backups`'s `create_dir_all` fail on every platform — reusing the same
        // trick `relocate.rs`'s own
        // `test_relocate_backups_leaves_the_source_untouched_when_the_destination_cannot_be_created`
        // test uses.
        std::fs::write(dst.path().join("backups"), b"not a directory").unwrap();

        let mut paths = test_paths(src_db.clone(), src_backups.clone());

        let result =
            change_diary_directory_inner(dst.path().to_path_buf(), &mut paths, cfg.path(), true);

        assert!(result.is_err(), "Expected Err, got: {:?}", result);
        assert!(
            src_db.exists(),
            "the old journal file must be untouched when relocation fails after staging"
        );
        assert!(
            src_backups.exists(),
            "the old backups directory must be untouched when relocation fails after staging"
        );
        assert_eq!(
            list_snapshots(&src_backups).unwrap().len(),
            1,
            "the source snapshot must remain intact"
        );
        assert!(
            !dst.path().join("diary.db.staging").exists(),
            "the staged database copy must be cleaned up when relocation fails"
        );
        assert!(
            !dst.path().join("diary.db").exists(),
            "no journal file must be left at the destination when relocation fails"
        );
        assert_eq!(
            paths.db_path, src_db,
            "state must still point at the original journal path"
        );
        assert_eq!(
            paths.user_backups, src_backups,
            "state must still point at the original backups directory"
        );
    }

    #[test]
    fn move_preserves_staging_sentinel_and_recovers_on_readonly_config() {
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join("app");
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let src_db = src_dir.join("diary.db");
        let src_backups = src_dir.join("backups").join("diary");
        let safety_dir = app_dir.join("safety").join("move-j1");
        {
            let conn = crate::db::create_database(&src_db, "pw-move".into()).unwrap();
            let entry = crate::db::DiaryEntry {
                id: 0,
                date: "2026-12-27".into(),
                title: "Move".into(),
                text: "<p>move-sentinel-proof</p>".into(),
                word_count: 1,
                date_created: "2026-12-27T00:00:00Z".into(),
                date_updated: "2026-12-27T00:00:00Z".into(),
                metadata: None,
                locked: false,
            };
            crate::db::insert_entry(&conn, &entry).unwrap();
            let ctx = crate::backup::BackupContext::fixture(&src_db, &src_backups, None);
            crate::backup::create_snapshot(&conn, &ctx, crate::backup::SnapshotTrigger::Manual)
                .unwrap();
        }

        let journal = crate::config::JournalConfig {
            id: "move-j1".into(),
            name: "Move".into(),
            path: src_dir.to_str().unwrap().into(),
            auto_key: None,
            user_backups_enabled: None,
            backups_folder: None,
            user_backups_dir: None,
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&app_dir, &[journal], "move-j1").unwrap();

        // Place an unrelated sentinel at the old predictable `diary.db.staging` filename.
        let sentinel_path = dst_dir.join("diary.db.staging");
        let sentinel_bytes = b"unrelated-user-staging-sentinel";
        std::fs::write(&sentinel_path, sentinel_bytes).unwrap();

        // 1. Make config.json read-only -> move must fail cleanly, preserve sentinel, original DB,
        //    original backups, and original registration, and roll back destination DB.
        let cfg_path = app_dir.join("config.json");
        let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&cfg_path, perms).unwrap();

        let mut paths = JournalPaths::build(
            &app_dir,
            src_db.clone(),
            src_backups.clone(),
            Some("move-j1".into()),
        )
        .unwrap();
        let err =
            change_diary_directory_inner(dst_dir.clone(), &mut paths, &app_dir, true).unwrap_err();
        assert!(err.contains("read-only"), "got: {err}");

        // Restore writable config permissions before verifying & retrying.
        let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
        // Test-only tempdir fixture cleanup; never ships to production.
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&cfg_path, perms).unwrap();

        assert_eq!(std::fs::read(&sentinel_path).unwrap(), sentinel_bytes);
        assert!(
            src_db.exists(),
            "original DB must survive failed config save"
        );
        assert!(
            !dst_dir.join("diary.db").exists(),
            "destination DB must be rolled back"
        );
        assert_eq!(
            crate::backup::list_snapshots(&src_backups).unwrap().len(),
            1
        );
        assert_eq!(
            crate::config::strict_journals(&app_dir).unwrap()[0].path,
            src_dir.to_str().unwrap()
        );

        // 2. Normal move succeeds, preserves sentinel, moves DB + backups, and reopens cleanly.
        change_diary_directory_inner(dst_dir.clone(), &mut paths, &app_dir, true).unwrap();
        assert_eq!(std::fs::read(&sentinel_path).unwrap(), sentinel_bytes);
        assert!(!src_db.exists());
        let dst_db = dst_dir.join("diary.db");
        assert!(dst_db.exists());
        assert_eq!(
            crate::config::strict_journals(&app_dir).unwrap()[0].path,
            dst_dir.to_str().unwrap()
        );
        let reopened = crate::db::open_database(&dst_db, "pw-move".into(), &safety_dir).unwrap();
        assert_eq!(
            crate::db::get_entries_by_date(&reopened, "2026-12-27").unwrap()[0].text,
            "<p>move-sentinel-proof</p>"
        );
        let dst_backups = dst_dir.join("backups").join("diary");
        assert_eq!(
            crate::backup::list_snapshots(&dst_backups).unwrap().len(),
            1
        );
    }

    #[test]
    fn move_refuses_late_destination_arrival_and_inaccessible_source() {
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join("app");
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let src_db = src_dir.join("diary.db");
        drop(crate::db::create_database(&src_db, "pw".into()).unwrap());
        let competing = b"late-arriving-competing-db";
        let dst_db = dst_dir.join("diary.db");

        let mut paths = test_paths(src_db.clone(), src_dir.join("backups").join("diary"));
        let err = change_diary_directory_inner_with_hook(
            dst_dir.clone(),
            &mut paths,
            &app_dir,
            false,
            |phase| {
                if phase == MovePhase::StagedAndVerified {
                    std::fs::write(&dst_db, competing).unwrap();
                }
            },
        )
        .unwrap_err();
        assert!(err.contains("already exists"), "got: {err}");
        assert_eq!(
            std::fs::read(&dst_db).unwrap(),
            competing,
            "competing destination must survive byte for byte"
        );
        assert!(src_db.exists(), "source DB must survive");

        // Inaccessible source (missing parent directory) must fail, not treat as absent new journal.
        let missing_src = tmp.path().join("unplugged_vol").join("diary.db");
        let mut bad_paths = test_paths(
            missing_src,
            tmp.path()
                .join("unplugged_vol")
                .join("backups")
                .join("diary"),
        );
        let err2 =
            change_diary_directory_inner(dst_dir, &mut bad_paths, &app_dir, false).unwrap_err();
        assert!(err2.contains("not reachable"), "got: {err2}");
    }

    #[test]
    fn move_reconcile_on_restart_retires_identical_old_copy_and_keeps_ambiguous_duplicate() {
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join("app");
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let src_db = src_dir.join("diary.db");
        let dst_db = dst_dir.join("diary.db");
        std::fs::write(&src_db, b"identical-db-bytes").unwrap();
        std::fs::write(&dst_db, b"identical-db-bytes").unwrap();
        let sha = crate::fs_publish::sha256_file_hex(&src_db).unwrap();

        let journal = crate::config::JournalConfig {
            id: "rec-j1".into(),
            name: "Rec".into(),
            path: src_dir.to_str().unwrap().into(),
            auto_key: None,
            user_backups_enabled: None,
            backups_folder: None,
            user_backups_dir: None,
            db_filename: None,
            require_all_auth: None,
        };
        crate::config::save_journals(&app_dir, &[journal], "rec-j1").unwrap();
        crate::config::commit_journal_move(
            &app_dir,
            "rec-j1",
            dst_dir.to_str().unwrap(),
            None,
            crate::config::PendingJournalMove {
                journal_id: "rec-j1".into(),
                move_id: "m1".into(),
                old_db_path: src_db.to_string_lossy().into_owned(),
                new_db_path: dst_db.to_string_lossy().into_owned(),
                old_backups_dir: src_dir.join("backups").to_string_lossy().into_owned(),
                new_backups_dir: dst_dir.join("backups").to_string_lossy().into_owned(),
                move_backups: false,
                source_sha256: Some(sha.clone()),
            },
        )
        .unwrap();

        // Identical old copy is retired on restart reconciliation.
        reconcile_pending_journal_move(&app_dir, "rec-j1").unwrap();
        assert!(!src_db.exists());
        assert!(dst_db.exists());
        assert!(crate::config::pending_journal_move(&app_dir, "rec-j1")
            .unwrap()
            .is_none());

        // Ambiguous duplicate (differing bytes at old path) is RETAINED, never deleted.
        std::fs::write(&src_db, b"different-modified-bytes").unwrap();
        crate::config::commit_journal_move(
            &app_dir,
            "rec-j1",
            dst_dir.to_str().unwrap(),
            None,
            crate::config::PendingJournalMove {
                journal_id: "rec-j1".into(),
                move_id: "m2".into(),
                old_db_path: src_db.to_string_lossy().into_owned(),
                new_db_path: dst_db.to_string_lossy().into_owned(),
                old_backups_dir: src_dir.join("backups").to_string_lossy().into_owned(),
                new_backups_dir: dst_dir.join("backups").to_string_lossy().into_owned(),
                move_backups: false,
                source_sha256: Some(sha),
            },
        )
        .unwrap();
        reconcile_pending_journal_move(&app_dir, "rec-j1").unwrap();
        assert_eq!(std::fs::read(&src_db).unwrap(), b"different-modified-bytes");
        assert!(dst_db.exists());
    }

    #[test]
    fn move_refuses_missing_session_for_unlocked_existing_journal() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();
        let db_path = src_dir.join("diary.db");
        let conn = crate::db::create_database(&db_path, "pw".into()).unwrap();
        let state = DiaryState::new(db_path.clone(), src_dir.join("backups"), app_dir);
        *state.db.lock().unwrap() = Some(conn);

        let (did_lock, res) =
            move_for_target(dst_dir.to_str().unwrap(), &state, false, None, None, None);
        assert!(!did_lock);
        assert!(
            res.unwrap_err()
                .contains("session confirmation is required"),
            "unlocked existing journal move without session must be rejected"
        );
        assert!(db_path.exists());
        assert!(!dst_dir.join("diary.db").exists());
    }

    #[test]
    fn move_rollback_preserves_replaced_destination_and_retains_original_on_dest_change() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();
        let src_db = src_dir.join("diary.db");
        let dst_db = dst_dir.join("diary.db");
        std::fs::write(&src_db, b"original-journal-bytes").unwrap();
        let j = crate::config::JournalConfig {
            id: "j-h02".into(),
            name: "H02".into(),
            path: src_dir.to_string_lossy().into_owned(),
            db_filename: Some("diary.db".into()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-h02").unwrap();
        let cfg_path = app_dir.join("config.json");
        let mut paths = crate::commands::auth::JournalPaths::build(
            &app_dir,
            src_db.clone(),
            src_dir.join("backups"),
            Some("j-h02".into()),
        )
        .unwrap();

        // 1. At DestinationPublished: replace dst_db AND make config.json read-only.
        // Rollback MUST NOT delete the concurrent replacement at dst_db!
        let res = change_diary_directory_inner_with_hook(
            dst_dir.clone(),
            &mut paths,
            &app_dir,
            false,
            |phase| {
                if phase == MovePhase::DestinationPublished {
                    std::fs::remove_file(&dst_db).unwrap();
                    std::fs::write(&dst_db, b"concurrent-replacement").unwrap();
                    let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
                    perms.set_readonly(true);
                    std::fs::set_permissions(&cfg_path, perms).unwrap();
                }
            },
        );
        let mut perms = std::fs::metadata(&cfg_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&cfg_path, perms).unwrap();
        assert!(res.is_err());
        assert_eq!(
            std::fs::read(&dst_db).unwrap(),
            b"concurrent-replacement",
            "rollback must not delete a concurrently replaced destination"
        );
        assert_eq!(std::fs::read(&src_db).unwrap(), b"original-journal-bytes");

        // 2. Clean dst_db, run move, and at ConfigCommitted tamper with dst_db.
        // Move MUST fail, preserve original src_db, restore registration back to src_dir,
        // and leave in-memory paths pointing to src_db!
        std::fs::remove_file(&dst_db).unwrap();
        let res2 = change_diary_directory_inner_with_hook(
            dst_dir.clone(),
            &mut paths,
            &app_dir,
            false,
            |phase| {
                if phase == MovePhase::ConfigCommitted {
                    std::fs::write(&dst_db, b"tampered-after-commit").unwrap();
                }
            },
        );
        assert!(
            res2.is_err(),
            "tampered destination must fail the move instead of reporting success"
        );
        assert_eq!(
            std::fs::read(&src_db).unwrap(),
            b"original-journal-bytes",
            "original must be preserved when destination changed before retirement"
        );
        assert_eq!(
            paths.db_path, src_db,
            "in-memory path must remain at src_db"
        );
        let restored = crate::config::strict_journals(&app_dir).unwrap();
        assert_eq!(
            restored[0].path,
            src_dir.to_string_lossy(),
            "config registration must be restored to original directory"
        );
    }

    #[test]
    fn move_reconcile_preserves_edited_destination_after_failed_source_deletion() {
        let dir = tempfile::TempDir::new().unwrap();
        let app_dir = dir.path().join("app");
        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();
        let src_db = src_dir.join("diary.db");
        let dst_db = dst_dir.join("diary.db");
        std::fs::write(&src_db, b"moved-v1-bytes").unwrap();
        std::fs::write(&dst_db, b"moved-v1-bytes").unwrap();
        let sha_v1 = crate::fs_publish::sha256_file_hex(&src_db).unwrap();

        let j = crate::config::JournalConfig {
            id: "j-edited".into(),
            name: "EditedDest".into(),
            path: src_dir.to_string_lossy().into_owned(),
            db_filename: Some("diary.db".into()),
            require_all_auth: None,
            auto_key: None,
            user_backups_enabled: None,
            user_backups_dir: None,
            backups_folder: None,
        };
        crate::config::save_journals(&app_dir, &[j], "j-edited").unwrap();
        // Move committed to dst_dir, but source deletion failed so PendingJournalMove remains.
        crate::config::commit_journal_move(
            &app_dir,
            "j-edited",
            dst_dir.to_str().unwrap(),
            None,
            crate::config::PendingJournalMove {
                journal_id: "j-edited".into(),
                move_id: "m-edit".into(),
                old_db_path: src_db.to_string_lossy().into_owned(),
                new_db_path: dst_db.to_string_lossy().into_owned(),
                old_backups_dir: src_dir.join("backups").to_string_lossy().into_owned(),
                new_backups_dir: dst_dir.join("backups").to_string_lossy().into_owned(),
                move_backups: false,
                source_sha256: Some(sha_v1),
            },
        )
        .unwrap();

        // User edits destination (so destination bytes advance beyond source_sha256).
        std::fs::write(&dst_db, b"moved-v2-newer-user-edits").unwrap();

        // 1. Disconnect destination folder (simulating unplugged removable volume):
        //    reconciliation MUST NOT roll back to src_dir!
        let offline_dst = dir.path().join("dst-offline");
        std::fs::rename(&dst_dir, &offline_dst).unwrap();
        let rolled_back_offline = reconcile_pending_journal_move(&app_dir, "j-edited").unwrap();
        assert!(
            !rolled_back_offline,
            "disconnected destination must never roll back to outdated original"
        );
        assert_eq!(
            crate::config::strict_journals(&app_dir).unwrap()[0].path,
            dst_dir.to_string_lossy()
        );
        assert!(
            crate::config::pending_journal_move(&app_dir, "j-edited")
                .unwrap()
                .is_some(),
            "pending move marker must be preserved while destination is offline"
        );

        // 2. Reconnect destination folder -> reconciliation preserves edited v2 destination!
        std::fs::rename(&offline_dst, &dst_dir).unwrap();
        let rolled_back = reconcile_pending_journal_move(&app_dir, "j-edited").unwrap();
        assert!(!rolled_back, "edited destination must never be rolled back");
        let after = crate::config::strict_journals(&app_dir).unwrap();
        assert_eq!(after[0].path, dst_dir.to_string_lossy());
        assert_eq!(
            std::fs::read(&dst_db).unwrap(),
            b"moved-v2-newer-user-edits"
        );
        assert!(crate::config::pending_journal_move(&app_dir, "j-edited")
            .unwrap()
            .is_none());
    }
}
