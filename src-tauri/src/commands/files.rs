use crate::commands::auth::{parse_confirmed_session, DiaryState};
use crate::commands::destination::ensure_safe_destination;
use std::io::Write;
use std::path::Path;
use tauri::{AppHandle, Manager, State};

pub(crate) fn validate_pdf_extension(file_path: &str) -> Result<(), String> {
    let ext = Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if ext != "pdf" {
        return Err(format!(
            "'{}' is not an allowed extension for PDF export",
            ext
        ));
    }
    Ok(())
}

/// Returns the raw bytes of a local image file.
///
/// Only `.jpg`, `.jpeg`, `.png`, `.gif`, `.webp`, and `.bmp` extensions are
/// permitted; any other path returns an error to limit this command's reach.
#[tauri::command]
pub fn read_file_bytes(path: String) -> Result<Vec<u8>, String> {
    let allowed = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if !allowed.contains(&ext.as_str()) {
        return Err(format!("'{}' is not an allowed image extension", ext));
    }
    std::fs::read(&path).map_err(|e| format!("Failed to read '{}': {}", path, e))
}

/// Publishes staged PDF bytes atomically to `file_path` under the initiating session's job
/// token, serialized against journal lock/switch transitions and rechecking protected
/// destinations at commit time.
pub(crate) fn write_pdf_file_inner(
    file_path: &str,
    bytes: &[u8],
    session: &str,
    job_token: &str,
    state: &DiaryState,
) -> Result<(), String> {
    write_pdf_file_inner_with_hook(file_path, bytes, session, job_token, state, || {})
}

pub(crate) fn write_pdf_file_inner_with_hook(
    file_path: &str,
    bytes: &[u8],
    session: &str,
    job_token: &str,
    state: &DiaryState,
    before_commit: impl FnOnce(),
) -> Result<(), String> {
    write_pdf_file_inner_with_hooks(
        file_path,
        bytes,
        session,
        job_token,
        state,
        || {},
        before_commit,
    )
}

pub(crate) fn write_pdf_file_inner_with_hooks(
    file_path: &str,
    bytes: &[u8],
    session: &str,
    job_token: &str,
    state: &DiaryState,
    before_stage: impl FnOnce(),
    before_commit: impl FnOnce(),
) -> Result<(), String> {
    validate_pdf_extension(file_path)?;
    let expected_session = parse_confirmed_session(session)?;

    // Reject cancelled/stale jobs BEFORE touching the filesystem so zero plaintext is staged.
    if !state.jobs.is_token_job_valid(job_token, expected_session) {
        state.jobs.retire_token_job(job_token);
        return Err(mini_diarium_core::job::ERR_CANCELLED.to_string());
    }

    let dest = Path::new(file_path);
    ensure_safe_destination(dest, state)?;

    // Resolve symlinks on an existing destination so atomic rename writes to the target.
    let target = if std::fs::symlink_metadata(dest).is_ok_and(|m| m.is_symlink()) {
        std::fs::canonicalize(dest).map_err(|e| format!("Failed to write PDF: {e}"))?
    } else {
        dest.to_path_buf()
    };
    if let Ok(meta) = std::fs::metadata(&target) {
        if !meta.is_file() || meta.permissions().readonly() {
            state.jobs.retire_token_job(job_token);
            return Err("Failed to write PDF: destination is a folder or read-only".to_string());
        }
    }

    // Re-check job validity immediately before creating the private staging file.
    if !state.jobs.is_token_job_valid(job_token, expected_session) {
        state.jobs.retire_token_job(job_token);
        return Err(mini_diarium_core::job::ERR_CANCELLED.to_string());
    }

    // Stage and fsync privately off the DB and jobs mutexes, checking cancellation between chunks.
    before_stage();
    let (staged_path, mut staged_file) =
        crate::fs_publish::create_private_staging_file(&target, "pdf").map_err(|e| {
            state.jobs.retire_token_job(job_token);
            format!("Failed to write PDF: {e}")
        })?;
    const CHUNK_SIZE: usize = 64 * 1024;
    let write_res = (|| -> Result<(), String> {
        for chunk in bytes.chunks(CHUNK_SIZE) {
            if !state.jobs.is_token_job_valid(job_token, expected_session) {
                return Err(mini_diarium_core::job::ERR_CANCELLED.to_string());
            }
            staged_file
                .write_all(chunk)
                .map_err(|e| format!("Failed to write PDF: {e}"))?;
        }
        if !state.jobs.is_token_job_valid(job_token, expected_session) {
            return Err(mini_diarium_core::job::ERR_CANCELLED.to_string());
        }
        staged_file
            .sync_all()
            .map_err(|e| format!("Failed to write PDF: {e}"))?;
        Ok(())
    })();
    drop(staged_file);
    if let Err(e) = write_res {
        if let Err(rm_err) = std::fs::remove_file(&staged_path) {
            if rm_err.kind() != std::io::ErrorKind::NotFound {
                log::warn!("Failed to clean up cancelled PDF staging file: {rm_err}");
            }
        }
        state.jobs.retire_token_job(job_token);
        return Err(e);
    }

    before_commit();

    // Perform potentially slow destination/config rechecks OUTSIDE the global `jobs` mutex so
    // an unavailable destination or slow share cannot delay OS-lock admission closure.
    if let Err(e) =
        ensure_safe_destination(dest, state).and_then(|()| ensure_safe_destination(&target, state))
    {
        let _ = std::fs::remove_file(&staged_path);
        state.jobs.retire_token_job(job_token);
        return Err(e);
    }

    // Hold the `jobs` mutex ONLY for the fast atomic rename on the same volume.
    let commit_res = state
        .jobs
        .validate_and_commit_token_job(job_token, expected_session, || {
            std::fs::rename(&staged_path, &target).map_err(|e| format!("Failed to write PDF: {e}"))
        });

    if commit_res.is_ok() {
        // Parent directory sync runs AFTER releasing the `jobs` mutex.
        crate::fs_publish::sync_parent_dir(&target);
    } else if let Err(rm_err) = std::fs::remove_file(&staged_path) {
        if rm_err.kind() != std::io::ErrorKind::NotFound {
            log::warn!("Failed to clean up rejected PDF staging file: {rm_err}");
        }
    }
    commit_res
}

/// Writes raw bytes to a `.pdf` file off the event thread, bound to the initiating PDF job token.
#[tauri::command]
pub async fn write_pdf_file(
    file_path: String,
    bytes: Vec<u8>,
    session: String,
    job_token: String,
    app: AppHandle,
) -> Result<(), String> {
    super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        write_pdf_file_inner(&file_path, &bytes, &session, &job_token, &state)
    })
    .await
}

/// Retires an uncommitted PDF export token if it is still the active job.
#[tauri::command]
pub fn retire_pdf_export(job_token: String, state: State<DiaryState>) {
    state.jobs.retire_token_job(&job_token);
}

const MAX_TEXT_FILE_BYTES: u64 = 1_048_576; // 1 MiB

/// Returns the UTF-8 contents of a local Markdown file.
///
/// Only `.md` is permitted; any other extension returns an error.
/// File size is capped at 1 MiB to prevent huge blobs in the editor.
#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let allowed = ["md"];
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if !allowed.contains(&ext.as_str()) {
        return Err(format!("'{}' is not an allowed text extension", ext));
    }
    let metadata =
        std::fs::metadata(&path).map_err(|e| format!("Failed to read '{}': {}", path, e))?;
    if metadata.len() > MAX_TEXT_FILE_BYTES {
        return Err("File is too large (max 1 MB)".to_string());
    }
    std::fs::read_to_string(&path).map_err(|e| format!("Failed to read '{}': {}", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_pdf_file_rejects_non_pdf_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let state = DiaryState::new(
            tmp.path().join("diary.db"),
            tmp.path().join("backups"),
            tmp.path().to_path_buf(),
        );
        assert!(write_pdf_file_inner("/tmp/test.txt", &[], "1", "tok", &state).is_err());
        assert!(write_pdf_file_inner("/tmp/test.json", &[], "1", "tok", &state).is_err());
        assert!(write_pdf_file_inner("/tmp/test", &[], "1", "tok", &state).is_err());
    }

    #[test]
    fn write_pdf_file_roundtrip_and_lock_invalidation_and_hardlink_rejection() {
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join("app");
        let out_dir = tmp.path().join("out");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        std::fs::write(app_dir.join("config.json"), b"{\"journals\":[]}").unwrap();

        let state = DiaryState::new(
            app_dir.join("diary.db"),
            app_dir.join("backups"),
            app_dir.clone(),
        );

        // 1. Valid token commits PDF atomically and leaves no temp residue.
        let pdf_path = out_dir.join("report.pdf");
        let (tok1, _) = state.jobs.begin_token_job("job-1".into(), 10).unwrap();
        let data = b"%PDF-1.4 valid";
        write_pdf_file_inner(pdf_path.to_str().unwrap(), data, "10", &tok1, &state).unwrap();
        assert_eq!(std::fs::read(&pdf_path).unwrap(), data);
        assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 1);

        // 2. Lock during paused commit rejects publication, preserves old PDF, leaves no temp files.
        let (tok2, _) = state.jobs.begin_token_job("job-2".into(), 10).unwrap();
        let err = write_pdf_file_inner_with_hook(
            pdf_path.to_str().unwrap(),
            b"%PDF-1.4 stale-after-lock",
            "10",
            &tok2,
            &state,
            || {
                let _closed = state.jobs.close();
            },
        )
        .unwrap_err();
        assert!(err.contains("cancelled"), "got: {err}");
        assert_eq!(
            std::fs::read(&pdf_path).unwrap(),
            data,
            "old PDF must survive"
        );
        assert_eq!(
            std::fs::read_dir(&out_dir).unwrap().count(),
            1,
            "no temp residue"
        );

        // 3. Renderer loss between IPCs: after lock, next export starts and stale token cannot retire it.
        let (tok3, _) = state.jobs.begin_token_job("job-3".into(), 11).unwrap();
        state.jobs.retire_token_job(&tok2); // stale retire is a no-op
        let pdf2 = out_dir.join("next.pdf");
        write_pdf_file_inner(pdf2.to_str().unwrap(), b"%PDF-next", "11", &tok3, &state).unwrap();
        assert_eq!(std::fs::read(&pdf2).unwrap(), b"%PDF-next");

        // 4. Hard link to config.json created after selection is rejected at commit.
        let alias = out_dir.join("alias.pdf");
        let (tok4, _) = state.jobs.begin_token_job("job-4".into(), 11).unwrap();
        let err_alias = write_pdf_file_inner_with_hook(
            alias.to_str().unwrap(),
            b"%PDF-overwrite-config",
            "11",
            &tok4,
            &state,
            || {
                std::fs::hard_link(app_dir.join("config.json"), &alias).unwrap();
            },
        )
        .unwrap_err();
        assert!(
            err_alias.contains("cannot be overwritten"),
            "got: {err_alias}"
        );
        assert_eq!(
            std::fs::read(app_dir.join("config.json")).unwrap(),
            b"{\"journals\":[]}"
        );
    }

    #[test]
    fn rejects_non_image_extensions() {
        assert!(read_file_bytes("diary.db".to_string()).is_err());
        assert!(read_file_bytes("config.json".to_string()).is_err());
        assert!(read_file_bytes("script.sh".to_string()).is_err());
    }

    #[test]
    fn rejects_missing_image_file() {
        // Extension is valid but the file doesn't exist
        let result = read_file_bytes("/tmp/nonexistent_test_image_12345.png".to_string());
        assert!(result.is_err());
    }

    #[test]
    fn reads_valid_image_file() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        // Rename to give it a .png extension
        let path = tmp.path().to_path_buf().with_extension("png");
        let _moved = tmp.persist(&path);
        std::fs::write(&path, b"fake-png-data").unwrap();

        let result = read_file_bytes(path.to_string_lossy().to_string());
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), b"fake-png-data");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_text_file_rejects_non_md() {
        assert!(read_text_file("diary.db".to_string()).is_err());
        assert!(read_text_file("export.json".to_string()).is_err());
        assert!(read_text_file("script.sh".to_string()).is_err());
        assert!(read_text_file("notes.txt".to_string()).is_err());
    }

    #[test]
    fn read_text_file_rejects_missing_file() {
        let result = read_text_file("/tmp/nonexistent_test_12345.md".to_string());
        assert!(result.is_err());
    }

    #[test]
    fn read_text_file_rejects_oversized_file() {
        let tmp = tempfile::Builder::new().suffix(".md").tempfile().unwrap();
        let path = tmp.path().to_string_lossy().to_string();
        // Write 1 MiB + 1 byte — one byte over the limit
        std::fs::write(&path, vec![b'a'; 1_048_577]).unwrap();
        let result = read_text_file(path);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("too large"));
    }

    #[test]
    fn read_text_file_reads_valid_md() {
        let tmp = tempfile::Builder::new().suffix(".md").tempfile().unwrap();
        let path = tmp.path().to_string_lossy().to_string();
        std::fs::write(&path, "# Hello\n").unwrap();
        let result = read_text_file(path);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "# Hello\n");
    }

    #[test]
    fn write_pdf_file_cancelled_job_performs_zero_disk_writes() {
        let dir = tempfile::tempdir().unwrap();
        let app_dir = dir.path().join("app");
        let data_dir = dir.path().join("data");
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        let db_path = data_dir.join("diary.db");
        let conn = crate::db::create_database(&db_path, "pw".into()).unwrap();
        let sid = conn.session_id();
        let state = DiaryState::new(db_path, data_dir.join("backups"), app_dir);
        *state.db.lock().unwrap() = Some(conn);

        let (token, control) = state
            .jobs
            .begin_token_job("pdf-cancel".into(), sid)
            .unwrap();
        control.cancel();

        let dest = out_dir.join("cancelled.pdf");
        let mut staging_entered = false;
        let err = write_pdf_file_inner_with_hooks(
            dest.to_str().unwrap(),
            b"%PDF-1.4\nsecret-diary-text",
            &sid.to_string(),
            &token,
            &state,
            || {
                staging_entered = true;
            },
            || {},
        )
        .unwrap_err();
        assert_eq!(err, mini_diarium_core::job::ERR_CANCELLED);
        assert!(
            !staging_entered,
            "cancelled PDF job must abort BEFORE entering staging (zero disk writes)"
        );

        // Zero files — neither destination nor staging temp — were ever created in out_dir.
        let entries: Vec<_> = std::fs::read_dir(&out_dir).unwrap().collect();
        assert!(
            entries.is_empty(),
            "cancelled PDF job must perform zero disk writes"
        );
    }
}
