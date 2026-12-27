use log::info;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

use super::DiaryState;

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

/// Check collisions and verify the copy before relocating any backups.
/// A new journal can change directories before its first database exists.
fn stage_database(
    current_db_path: &std::path::Path,
    new_db_path: &std::path::Path,
) -> Result<Option<PathBuf>, String> {
    if !current_db_path.exists() {
        return Ok(None);
    }
    if new_db_path.exists() {
        return Err("A journal file already exists at the chosen location. \
             Move or remove it first, then try again."
            .to_string());
    }

    let staged_db_path =
        new_db_path.with_file_name(format!("{}.staging", journal_filename(current_db_path)));
    let source_len = std::fs::metadata(current_db_path)
        .map_err(|e| format!("Failed to read journal file: {}", e))?
        .len();
    let copied_bytes = std::fs::copy(current_db_path, &staged_db_path)
        .map_err(|e| format!("Failed to copy journal file: {}", e))?;
    if copied_bytes != source_len {
        let _ = std::fs::remove_file(&staged_db_path);
        return Err(format!(
            "Copy of the journal file was incomplete ({copied_bytes} of {source_len} bytes) \
                 — the journal was not moved"
        ));
    }
    Ok(Some(staged_db_path))
}

fn finish_move(
    staged_db_path: PathBuf,
    current_db_path: &std::path::Path,
    new_db_path: &std::path::Path,
    move_backups: bool,
) -> Result<(), String> {
    std::fs::rename(&staged_db_path, new_db_path).map_err(|e| {
        let _ = std::fs::remove_file(&staged_db_path);
        format!("Failed to move journal file to destination: {}", e)
    })?;
    // The one step with no earlier safe rollback: the destination now holds a verified
    // copy, so a failure here is not data loss, but it does leave two copies of the
    // journal on disk until the user resolves it manually.
    std::fs::remove_file(current_db_path).map_err(|e| {
        format!(
            "The journal was copied to the new location{}, but the old file at {} could \
                 not be removed: {}. Verify the journal opens correctly at the new location, \
                 then manually delete the old file before retrying.",
            if move_backups {
                " and its backups were relocated"
            } else {
                ""
            },
            current_db_path.display(),
            e
        )
    })
}

fn change_diary_directory_inner(
    new_dir_path: PathBuf,
    paths: &mut super::JournalPaths,
    app_data_dir: &std::path::Path,
    move_backups: bool,
) -> Result<(), String> {
    if !new_dir_path.is_dir() {
        return Err("Selected directory does not exist".to_string());
    }

    let current_db_path = &paths.db_path;
    let db_filename = journal_filename(current_db_path);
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
        move_destination(app_data_dir, current_db_path, &new_dir_path)?;

    let staged = stage_database(current_db_path, &new_db_path)?;
    if move_backups {
        if let Err(e) = crate::backup::relocate_backups(&paths.user_backups, &new_backups_dir) {
            if let Some(path) = staged {
                let _ = std::fs::remove_file(path);
            }
            return Err(e);
        }
    }

    if let Some(staged_db_path) = staged {
        finish_move(staged_db_path, current_db_path, &new_db_path, move_backups)?;
    }

    // Persist choice and update in-memory state under the config serialization boundary.
    if let Some(i) = moving {
        let moved_id = journals[i].id.clone();
        let new_path_str = new_dir_path.to_string_lossy().into_owned();
        let backups_folder = journals[i].backups_folder.clone();
        crate::config::mutate_journals(app_data_dir, false, |latest, active_id| {
            let mut matches = latest
                .iter()
                .enumerate()
                .filter_map(|(idx, j)| (j.id == moved_id).then_some(idx));
            let idx = match (matches.next(), matches.next()) {
                (Some(idx), None) => idx,
                (None, _) => return Err("Journal not found".to_string()),
                (Some(_), Some(_)) => {
                    return Err("Ambiguous journal ID in configuration".to_string())
                }
            };
            let mut entry = latest.remove(idx);
            entry.path = new_path_str;
            entry.backups_folder = backups_folder;
            crate::config::assign_backup_folder(&mut entry, latest, false)?;
            latest.insert(idx, entry);
            *active_id = Some(moved_id);
            Ok((true, ()))
        })?;
    } else {
        crate::config::save_diary_dir(app_data_dir, &new_dir_path)?;
    }
    paths.db_path = new_db_path;
    paths.user_backups = new_backups_dir;
    Ok(())
}

/// Locking waits for file release and can race a journal switch. Check the
/// whole selection again under backup_ops before changing any files.
fn lock_for_move<'a>(
    state: &'a DiaryState,
    paths: &super::JournalPaths,
) -> Result<std::sync::MutexGuard<'a, ()>, String> {
    crate::commands::backup_triggers::snapshot_before_destructive(state, "change_diary_directory");

    // Auto-lock: close the DB connection before moving the file.
    // Safe on all platforms — SQLite holds a file lock while open. `AwaitFileRelease`
    // because the lock-time snapshot runs on a background thread that keeps the file open;
    // moving it out from under that handle fails on Windows.
    if super::lock_diary_inner_with(state, super::LockCompletion::AwaitFileRelease)? {
        info!("Journal auto-locked for directory change");
    }

    let ops = state
        .backup_ops
        .lock()
        .map_err(|_| "Journal state lock failed")?;
    if &state.paths()? != paths {
        return Err("Journal selection changed".into());
    }
    Ok(ops)
}

/// Auto-lock and move without emitting events. The command handles notification.
pub(crate) fn change_diary_directory_with_auto_lock_inner(
    new_dir: &str,
    state: &DiaryState,
    move_backups: bool,
) -> Result<(), String> {
    // Refuse an unusable destination **before** anything is snapshotted, locked, or moved.
    // This path reaches the same folder chooser as journal creation, so on Flatpak it can hand
    // back the same per-grant `/run/user/*/doc/` handle — and here that is worse than a bad
    // config entry: the live database is *relocated* to a path that later stops resolving.
    // Moving a journal inside a `backups/` tree is refused for the same reason it cannot be
    // opened from one — retention prunes files there.
    let mut paths = state.paths()?;
    super::validate_destination(
        &state.app_data_dir,
        new_dir,
        Some(journal_filename(&paths.db_path)),
    )?;

    let _no_jobs = state.jobs.close();
    // The pre-move snapshot stays in app data even when the user history moves.
    let _ops = lock_for_move(state, &paths)?;
    change_diary_directory_inner(
        PathBuf::from(new_dir),
        &mut paths,
        &state.app_data_dir,
        move_backups,
    )?;
    state.publish(paths)?;
    info!("Journal directory changed");
    Ok(())
}

/// Changes the directory where the diary file is stored.
///
/// The diary must be locked before calling this command. The file is moved
/// (copy + delete) to the new directory, and the choice is persisted in
/// `{app_data_dir}/config.json` so the app finds it on the next launch.
///
/// If both the current directory and the new directory already contain a
/// `diary.db`, the command refuses to proceed to avoid data loss.
///
/// `move_backups` controls whether the journal's existing backup history moves alongside it
/// (TODO-0098 Task 5.1). When `false`, the history is left behind at the old location and the
/// frontend is responsible for telling the user so.
#[tauri::command]
pub async fn change_diary_directory(
    new_dir: String,
    move_backups: bool,
    app: AppHandle,
) -> Result<(), String> {
    super::super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        let (was_unlocked, result) = move_from_open_journal(&new_dir, &state, move_backups);
        // Emit regardless of move outcome — the DB is already locked at this point if was_unlocked.
        if was_unlocked {
            super::emit_diary_locked(app, "directory change");
        }
        result
    })
    .await
}

/// Moves the journal and returns whether it was open before.
pub(crate) fn move_from_open_journal(
    new_dir: &str,
    state: &DiaryState,
    move_backups: bool,
) -> (bool, Result<(), String>) {
    // A running job holds the journal, so it must stop before anything reads `db`.
    let _no_jobs = state.jobs.close();
    let was_unlocked = state.db.lock().is_ok_and(|db| db.is_some());
    let result = change_diary_directory_with_auto_lock_inner(new_dir, state, move_backups);
    (was_unlocked, result)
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
        std::fs::write(&db, b"fixture").unwrap();
        crate::config::save_diary_dir(app, db.parent().unwrap()).unwrap();
        let original = crate::config::load_journals(app).remove(0);
        let (_, user) = crate::config::registered_paths(&original).unwrap();
        state
            .select_paths(db, user, Some(original.id.clone()))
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
            lock_for_move(&state, &original).unwrap_err(),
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
        let dst = tempfile::tempdir().unwrap();
        let cfg = tempfile::tempdir().unwrap();

        // db_path doesn't exist yet (fresh install scenario)
        let nonexistent = dst.path().join("nonexistent/diary.db");
        let mut paths = test_paths(nonexistent.clone(), dst.path().join("nonexistent/backups"));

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

        // Occupy the staged copy's destination path with a directory, so `fs::copy` into it
        // fails on every platform without needing a permissions trick.
        std::fs::create_dir_all(dst.path().join("diary.db.staging")).unwrap();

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
}
