//! Moving a backups directory alongside a relocated journal (TODO-0098 Task 5.1).
//!
//! `change_diary_directory` moves `diary.db` to a new folder; this is what lets its backup
//! history follow along, instead of being silently stranded at the old location.

use std::fs;
use std::io::Read;
use std::path::Path;

use log::{info, warn};

use super::manifest::{self, Manifest};
use super::store::{is_snapshot_file_name, FsSnapshotStore};

/// Strictly enumerates every backup snapshot file in `dir`, propagating directory-listing,
/// entry, and metadata failures instead of degrading to an empty or partial list.
fn strict_list_snapshot_files(dir: &Path) -> Result<Vec<(String, u64)>, String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to list backups directory {}: {e}", dir.display()))?;
    let mut snapshots = Vec::new();
    for entry_res in entries {
        let entry =
            entry_res.map_err(|e| format!("Failed to read entry in backups directory: {e}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_snapshot_file_name(&name) {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|e| format!("Failed to inspect backup {name}: {e}"))?;
        if !meta.is_file() {
            return Err(format!(
                "Backup entry {name} is not a regular file — move aborted for safety"
            ));
        }
        snapshots.push((name, meta.len()));
    }
    snapshots.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(snapshots)
}

/// Copies and verifies every snapshot and merges the manifest from `old_dir` into `new_dir`,
/// without deleting `old_dir`. Call [`retire_old_backups`] only after the journal registration
/// durably points to the new location.
///
/// Uses strict fallible directory enumeration and exclusive private staging + no-replace
/// publication for every individual backup file.
pub fn copy_backups_for_move(old_dir: &Path, new_dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(old_dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("Failed to inspect the backups directory: {e}")),
        Ok(meta) if !meta.is_dir() => {
            return Err("Backups path is not a directory".to_string());
        }
        Ok(_) => {}
    }

    // Strict fallible inventory before creating or mutating anything at the destination.
    let source_files = strict_list_snapshot_files(old_dir)?;

    fs::create_dir_all(new_dir)
        .map_err(|e| format!("Failed to create the new backups directory: {e}"))?;

    let old_store = FsSnapshotStore::new(old_dir);
    let new_store = FsSnapshotStore::new(new_dir);

    // Reconcile metadata records for manifest preservation, but drive the copy loop from
    // `source_files` so a directory-listing error can never silently produce an empty copy.
    let old_manifest = manifest::load_reconciled(old_dir, &old_store);
    let new_manifest = manifest::load_reconciled(new_dir, &new_store);

    for (file_name, expected_len) in &source_files {
        let source = old_dir.join(file_name);
        let dest = new_dir.join(file_name);
        match fs::symlink_metadata(&dest) {
            Ok(meta) if meta.is_file() => {
                let identical = files_have_identical_content(&source, &dest, *expected_len)
                    .map_err(|e| format!("Failed to compare backup {file_name}: {e}"))?;
                if identical {
                    continue;
                }
                return Err(format!(
                    "A different file already exists at the destination for backup {file_name} \
                     — the move was aborted to avoid discarding either snapshot"
                ));
            }
            Ok(_) => {
                return Err(format!(
                    "A non-regular entry already exists at the destination for backup {file_name} \
                     — the move was aborted"
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "Failed to inspect destination backup {file_name}: {e}"
                ));
            }
        }

        relocate_one_file(&source, new_dir, file_name, *expected_len)?;
    }

    let merged = merge_manifests(new_manifest, old_manifest);
    manifest::save(new_dir, &merged)?;

    info!(
        "Backups copied to {}: {} snapshot(s)",
        new_dir.display(),
        source_files.len()
    );

    Ok(true)
}

/// Safely retires snapshots in `old_dir` only after verifying each individual snapshot exists
/// with byte-identical content in `new_dir`. Never recursively deletes unverified, late-arriving,
/// or unrelated files.
pub fn retire_old_backups(old_dir: &Path, new_dir: &Path) {
    match fs::symlink_metadata(old_dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            warn!("Could not inspect old backups directory for retirement: {e}");
            return;
        }
        Ok(meta) if !meta.is_dir() => return,
        Ok(_) => {}
    }

    let source_files = match strict_list_snapshot_files(old_dir) {
        Ok(list) => list,
        Err(e) => {
            warn!("Refusing to retire old backups after strict listing failure: {e}");
            return;
        }
    };

    let mut all_retired = true;
    for (file_name, expected_len) in &source_files {
        let old_file = old_dir.join(file_name);
        let new_file = new_dir.join(file_name);
        let verified = fs::symlink_metadata(&new_file).is_ok_and(|m| m.is_file())
            && files_have_identical_content(&old_file, &new_file, *expected_len).unwrap_or(false);
        if verified {
            if let Err(e) = fs::remove_file(&old_file) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    all_retired = false;
                    warn!("Could not remove verified old backup {file_name}: {e}");
                }
            }
        } else {
            all_retired = false;
            warn!(
                "Preserving old backup {file_name}: destination copy could not be verified \
                 byte-for-byte"
            );
        }
    }

    if !all_retired {
        return;
    }

    // Remove only known backup metadata and temp artifacts, never arbitrary files.
    if let Ok(entries) = fs::read_dir(old_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_known_artifact = name == "manifest.json"
                || name == "manifest.json.tmp"
                || (name.starts_with("relocating-") && name.ends_with(".tmp"))
                || (name.starts_with("snapshot-") && name.ends_with(".tmp"));
            if is_known_artifact {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    // Non-recursive remove_dir: succeeds only if old_dir is now completely empty, so any
    // unrelated or late-arriving file or subdirectory is preserved intact.
    if let Err(e) = fs::remove_dir(old_dir) {
        if e.kind() != std::io::ErrorKind::NotFound {
            warn!("Old backups directory retained (not empty or busy): {e}");
        }
    }
}

pub fn relocate_backups(old_dir: &Path, new_dir: &Path) -> Result<(), String> {
    if copy_backups_for_move(old_dir, new_dir)? {
        retire_old_backups(old_dir, new_dir);
    }
    Ok(())
}

/// Copies `source` into `dest_dir` under `file_name` using an exclusive, private, randomly
/// named staging file and no-replace publication (`publish_file_no_replace`).
fn relocate_one_file(
    source: &Path,
    dest_dir: &Path,
    file_name: &str,
    expected_len: u64,
) -> Result<(), String> {
    let dest = dest_dir.join(file_name);
    let (staged, mut staged_file) =
        crate::fs_publish::create_private_staging_file(&dest, "relocate-bak")?;

    let result = (|| -> Result<(), String> {
        let mut src_file = fs::File::open(source)
            .map_err(|e| format!("Failed to open backup {file_name}: {e}"))?;
        let copied_bytes = std::io::copy(&mut src_file, &mut staged_file)
            .map_err(|e| format!("Failed to copy backup {file_name}: {e}"))?;
        staged_file
            .sync_all()
            .map_err(|e| format!("Failed to sync staged backup {file_name}: {e}"))?;
        drop(staged_file);

        if copied_bytes != expected_len {
            return Err(format!(
                "Copy of backup {file_name} was incomplete ({copied_bytes} of {expected_len} \
                 bytes) — the backups directory was not moved"
            ));
        }
        let identical = files_have_identical_content(source, &staged, expected_len)
            .map_err(|e| format!("Failed to verify the staged copy of backup {file_name}: {e}"))?;
        if !identical {
            return Err(format!(
                "The staged copy of backup {file_name} did not match its source after copying \
                 — the backups directory was not moved"
            ));
        }

        match crate::fs_publish::publish_file_no_replace(&staged, &dest) {
            Ok(()) => {
                // Clean up any legacy predictable temp file from older versions.
                let _ = fs::remove_file(dest_dir.join(format!("relocating-{file_name}.tmp")));
                Ok(())
            }
            Err(crate::fs_publish::PublishError::AlreadyExists) => {
                // Concurrent arrival at dest: preserve it if different, accept only if identical.
                let same = files_have_identical_content(source, &dest, expected_len)
                    .map_err(|e| format!("Failed to compare colliding backup {file_name}: {e}"))?;
                let _ = fs::remove_file(&staged);
                if same {
                    Ok(())
                } else {
                    Err(format!(
                        "A different file already exists at the destination for backup \
                         {file_name} — the move was aborted to avoid discarding either snapshot"
                    ))
                }
            }
            Err(e) => Err(format!(
                "Failed to finalize relocated backup {file_name}: {e}"
            )),
        }
    })();

    if result.is_err() {
        // Never touch `source` or a final `dest`; only our exclusive staged temp is ours to discard.
        let _ = fs::remove_file(&staged);
    }

    result
}

/// Unions two manifests' snapshot lists by file name. `dest`'s own record wins on a collision
/// — an unlikely same-second write from both sides — and the more recent failure record is
/// kept, since it is the more informative one for the health indicator.
fn merge_manifests(mut dest: Manifest, mut src: Manifest) -> Manifest {
    src.snapshots
        .retain(|s| !dest.snapshots.iter().any(|d| d.file_name == s.file_name));
    dest.snapshots.append(&mut src.snapshots);

    dest.last_failure = match (dest.last_failure.take(), src.last_failure) {
        (Some(d), Some(s)) if s.at > d.at => Some(s),
        (Some(d), _) => Some(d),
        (None, s) => s,
    };

    dest.sorted()
}

/// Compares two files' content without reading either fully into memory — snapshots are whole
/// SQLite database files and can run to hundreds of MB (`src-tauri/CLAUDE.md` gotcha #6).
/// `expected_len` is the source snapshot's already-known byte size: a length mismatch against
/// `b` is checked first as a cheap short-circuit before any streaming comparison runs.
fn files_have_identical_content(a: &Path, b: &Path, expected_len: u64) -> std::io::Result<bool> {
    if fs::metadata(b)?.len() != expected_len {
        return Ok(false);
    }

    const CHUNK_SIZE: usize = 64 * 1024;
    let mut reader_a = fs::File::open(a)?;
    let mut reader_b = fs::File::open(b)?;
    let mut buf_a = [0u8; CHUNK_SIZE];
    let mut buf_b = [0u8; CHUNK_SIZE];

    loop {
        let filled_a = read_full(&mut reader_a, &mut buf_a)?;
        let filled_b = read_full(&mut reader_b, &mut buf_b)?;
        if filled_a != filled_b || buf_a[..filled_a] != buf_b[..filled_b] {
            return Ok(false);
        }
        if filled_a == 0 {
            return Ok(true);
        }
    }
}

/// Reads into `buf` until it is full or the reader is exhausted, unlike a single `Read::read`
/// call, which is free to return fewer bytes than requested even mid-file.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
    use crate::db::{create_database, insert_entry, DiaryEntry};

    fn entry(date: &str, title: &str) -> DiaryEntry {
        DiaryEntry {
            id: 0,
            date: date.to_string(),
            title: title.to_string(),
            text: "body".to_string(),
            word_count: 1,
            date_created: format!("{date}T00:00:00Z"),
            date_updated: format!("{date}T00:00:00Z"),
            metadata: None,
            locked: false,
        }
    }

    /// A journal, with one snapshot already taken into `backups_dir`.
    struct Seeded {
        _dir: tempfile::TempDir,
        backups_dir: std::path::PathBuf,
    }

    fn seed(name: &str) -> Seeded {
        let dir = tempfile::Builder::new()
            .prefix(&format!("mini-diarium-relocate-{name}-"))
            .tempdir()
            .unwrap();
        let db_path = dir.path().join("diary.db");
        let backups_dir = dir.path().join("backups").join("diary");
        let db = create_database(&db_path, "test_password".to_string()).unwrap();
        insert_entry(&db, &entry("2024-01-15", "Seed")).unwrap();

        create_snapshot(
            &db,
            &BackupContext::fixture(&db_path, &backups_dir, Some("0.7.0")),
            SnapshotTrigger::Manual,
        )
        .unwrap();

        Seeded {
            _dir: dir,
            backups_dir,
        }
    }

    /// Renames the single snapshot in `backups_dir`, on disk and in its manifest record, to a
    /// fixed past timestamp. File names have one-second resolution, so two journals seeded
    /// back to back can otherwise produce the same name.
    fn backdate_snapshot(backups_dir: &Path) -> String {
        let file_name = "backup-2024-02-01-12h00m00.db".to_string();
        let store = FsSnapshotStore::new(backups_dir);
        let mut manifest = manifest::load_reconciled(backups_dir, &store);
        assert_eq!(manifest.snapshots.len(), 1);
        let record = &mut manifest.snapshots[0];
        fs::rename(
            backups_dir.join(&record.file_name),
            backups_dir.join(&file_name),
        )
        .unwrap();
        record.file_name = file_name.clone();
        record.created_at = "2024-02-01T12:00:00Z".parse().unwrap();
        manifest::save(backups_dir, &manifest).unwrap();
        file_name
    }

    #[test]
    fn test_relocate_backups_preserves_trigger_and_verified_fields() {
        let seeded = seed("preserve");
        let before = list_snapshots(&seeded.backups_dir).unwrap();
        assert_eq!(before.len(), 1);
        assert!(before[0].verified, "a freshly written snapshot is verified");
        assert_eq!(before[0].trigger, SnapshotTrigger::Manual);
        assert!(before[0].sqlite_change_counter.is_some());

        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");

        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();

        assert!(
            !seeded.backups_dir.exists(),
            "the old backups directory must be gone after a successful move"
        );
        let after = list_snapshots(&new_dir).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].file_name, before[0].file_name);
        assert_eq!(
            after[0].trigger,
            SnapshotTrigger::Manual,
            "the trigger must not be downgraded to Adopted by the move"
        );
        assert!(
            after[0].verified,
            "the verified flag must not be reset to false by the move"
        );
        assert_eq!(
            after[0].sqlite_change_counter, before[0].sqlite_change_counter,
            "the change counter must not be lost — that would silently break deduplication"
        );
    }

    #[test]
    fn test_relocate_backups_is_a_noop_when_old_dir_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let old_dir = dir.path().join("never-existed");
        let new_dir = dir.path().join("new");

        relocate_backups(&old_dir, &new_dir).unwrap();

        assert!(
            !new_dir.exists(),
            "a no-op move must not create the destination either"
        );
    }

    #[test]
    fn test_relocate_backups_merges_into_a_destination_that_already_has_snapshots() {
        let seeded = seed("merge-src");
        let dest_seed = seed("merge-dest");
        let source_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let dest_name = backdate_snapshot(&dest_seed.backups_dir);

        relocate_backups(&seeded.backups_dir, &dest_seed.backups_dir).unwrap();

        let merged = list_snapshots(&dest_seed.backups_dir).unwrap();
        let names: Vec<_> = merged.iter().map(|s| s.file_name.as_str()).collect();
        assert_eq!(
            names,
            [source_name.as_str(), dest_name.as_str()],
            "both the pre-existing destination snapshot and the relocated one must be present"
        );
        assert!(
            merged.iter().all(|s| s.trigger == SnapshotTrigger::Manual),
            "neither snapshot may lose its manifest record in the merge"
        );
        assert!(!seeded.backups_dir.exists());
    }

    #[test]
    fn test_relocate_backups_aborts_on_a_same_name_different_content_collision() {
        let seeded = seed("collision");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let source_content = fs::read(seeded.backups_dir.join(&file_name)).unwrap();

        // A file already occupying the exact destination name the relocated snapshot would
        // use, but with different content. Names are timestamp-derived, so this is an edge
        // case, not the common path — but a genuine content collision must abort the move
        // rather than silently discard either snapshot.
        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");
        fs::create_dir_all(&new_dir).unwrap();
        fs::write(new_dir.join(&file_name), b"already here, untouched").unwrap();

        let result = relocate_backups(&seeded.backups_dir, &new_dir);

        assert!(
            result.is_err(),
            "a same-name collision with differing content must abort the move"
        );
        assert!(
            result.unwrap_err().contains(&file_name),
            "the error must name the colliding file"
        );
        assert_eq!(
            fs::read(new_dir.join(&file_name)).unwrap(),
            b"already here, untouched",
            "the destination's original (different) content must be unchanged"
        );
        assert!(
            seeded.backups_dir.exists(),
            "the source directory must survive an aborted relocation"
        );
        assert_eq!(
            fs::read(seeded.backups_dir.join(&file_name)).unwrap(),
            source_content,
            "the source snapshot's content must be unchanged"
        );
    }

    #[test]
    fn test_relocate_backups_skips_a_same_name_identical_content_collision() {
        let seeded = seed("identical-collision");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let source_content = fs::read(seeded.backups_dir.join(&file_name)).unwrap();

        // The exact same snapshot bytes, under the same name, already at the destination —
        // e.g. a retried relocation that copied this file before an earlier attempt failed.
        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");
        fs::create_dir_all(&new_dir).unwrap();
        fs::write(new_dir.join(&file_name), &source_content).unwrap();

        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();

        assert!(
            !seeded.backups_dir.exists(),
            "the source is still fully relocated when the only collision is byte-identical"
        );
        assert_eq!(
            fs::read(new_dir.join(&file_name)).unwrap(),
            source_content,
            "the destination must retain the identical snapshot content"
        );
    }

    #[test]
    fn test_relocate_backups_leaves_the_source_untouched_when_the_destination_cannot_be_created() {
        // Portable sibling of the write-permission variant below (which is Unix-only): a
        // regular file occupying a path one of `new_dir`'s ancestors needs to be makes
        // `create_dir_all` fail on every platform, so this half of the "source survives any
        // failure" invariant is verified on Windows too.
        let seeded = seed("dest-blocked");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();

        let blocker = seeded._dir.path().join("blocker-file");
        fs::write(&blocker, b"not a directory").unwrap();
        let new_dir = blocker.join("backups").join("diary");

        let result = relocate_backups(&seeded.backups_dir, &new_dir);

        assert!(
            result.is_err(),
            "a destination that cannot be created must be rejected"
        );
        assert!(
            seeded.backups_dir.join(&file_name).exists(),
            "the source snapshot must survive when the destination cannot even be created"
        );
        assert!(!new_dir.exists());
    }

    // ── Task F2: crash-safe, retryable relocation ─────────────────────────────────────

    #[test]
    fn test_relocate_backups_failed_staged_copy_leaves_no_final_file_and_retries() {
        let seeded = seed("failed-staged-copy");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let source_content = fs::read(seeded.backups_dir.join(&file_name)).unwrap();

        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");
        fs::create_dir_all(&new_dir).unwrap();

        // Fault injection: occupy the destination filename with a directory so relocation
        // fails cross-platform without clobbering anything or leaving a final snapshot.
        let blocker_path = new_dir.join(&file_name);
        fs::create_dir_all(&blocker_path).unwrap();

        let result = relocate_backups(&seeded.backups_dir, &new_dir);
        assert!(
            result.is_err(),
            "a failed staged copy must fail the relocation"
        );
        assert!(
            blocker_path.is_dir(),
            "existing non-regular destination entry must remain untouched"
        );
        assert!(
            seeded.backups_dir.join(&file_name).exists(),
            "the source must survive a failed staged copy"
        );

        // Clear the fault and retry — a fresh attempt must now succeed cleanly.
        fs::remove_dir_all(&blocker_path).unwrap();
        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();

        assert_eq!(
            fs::read(new_dir.join(&file_name)).unwrap(),
            source_content,
            "the retry must relocate the real snapshot content"
        );
        assert!(
            !seeded.backups_dir.exists(),
            "a successful retry must remove the source directory"
        );
        assert!(
            !new_dir.join(format!("relocating-{file_name}.tmp")).exists(),
            "no staged temp file must survive a successful relocation"
        );
    }

    #[test]
    fn test_relocate_backups_resumes_from_a_complete_final_file_before_manifest_save() {
        let seeded = seed("resume-from-final-file");
        let before = list_snapshots(&seeded.backups_dir).unwrap();
        assert_eq!(before.len(), 1);
        let file_name = before[0].file_name.clone();

        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");

        // A first attempt completes in full: file staged, verified, renamed, manifest saved,
        // source removed.
        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();
        assert!(!seeded.backups_dir.exists());
        let source_content = fs::read(new_dir.join(&file_name)).unwrap();

        // Simulate a crash on the very last line of a second relocation attempt against the
        // same source — after the destination file and its manifest record are both already
        // correct and durable, but before `old_dir` itself was removed — by recreating the
        // source directory with byte-identical content, exactly what that crash window leaves
        // behind for the next retry to find.
        fs::create_dir_all(&seeded.backups_dir).unwrap();
        fs::copy(
            new_dir.join(&file_name),
            seeded.backups_dir.join(&file_name),
        )
        .unwrap();

        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();

        assert!(
            !seeded.backups_dir.exists(),
            "the resumed retry must remove the source directory again"
        );
        assert_eq!(
            fs::read(new_dir.join(&file_name)).unwrap(),
            source_content,
            "the already-complete final file must be left as-is, not re-copied"
        );
        let after = list_snapshots(&new_dir).unwrap();
        assert_eq!(
            after.len(),
            1,
            "resuming past an already-complete file must not duplicate its manifest entry"
        );
        assert_eq!(
            after[0].trigger, before[0].trigger,
            "resuming past an already-complete file must still preserve its manifest trigger"
        );
        assert_eq!(
            after[0].verified, before[0].verified,
            "resuming past an already-complete file must still preserve its verified flag"
        );
        assert_eq!(
            after[0].sqlite_change_counter, before[0].sqlite_change_counter,
            "resuming past an already-complete file must still preserve its change counter"
        );
        assert!(
            !new_dir.join(format!("relocating-{file_name}.tmp")).exists(),
            "no staged temp file must be left behind by a resumed relocation"
        );
    }

    #[test]
    fn test_relocate_backups_ignores_and_replaces_stale_temporary_files() {
        let seeded = seed("stale-temp");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let source_content = fs::read(seeded.backups_dir.join(&file_name)).unwrap();

        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");
        fs::create_dir_all(&new_dir).unwrap();
        // A leftover staged file for this exact snapshot name, from some earlier interrupted
        // attempt — garbage bytes, not a valid partial copy.
        fs::write(
            new_dir.join(format!("relocating-{file_name}.tmp")),
            b"stale leftover, not a real copy",
        )
        .unwrap();

        relocate_backups(&seeded.backups_dir, &new_dir).unwrap();

        assert_eq!(
            fs::read(new_dir.join(&file_name)).unwrap(),
            source_content,
            "the stale temp file's garbage content must never reach the final name"
        );
        assert!(
            !new_dir.join(format!("relocating-{file_name}.tmp")).exists(),
            "the stale temp file must not survive a successful relocation"
        );
        assert!(!seeded.backups_dir.exists());
    }

    #[cfg(unix)]
    #[test]
    fn test_relocate_backups_deletes_the_source_only_after_a_successful_copy() {
        use std::fs::Permissions;
        use std::os::unix::fs::PermissionsExt;

        let seeded = seed("partial-failure");
        let file_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();

        // A destination that exists but cannot be written into: `create_dir_all` is a no-op
        // against an existing directory, but every `fs::copy` into it fails. This forces the
        // one failure path that matters here — a copy that does not complete — without relying
        // on a race that a single-threaded test cannot otherwise construct, since a reconciled
        // manifest's `byte_size` is always re-derived from the file actually on disk.
        let new_dir = seeded
            ._dir
            .path()
            .join("elsewhere")
            .join("backups")
            .join("diary");
        fs::create_dir_all(&new_dir).unwrap();
        fs::set_permissions(&new_dir, Permissions::from_mode(0o500)).unwrap();

        let result = relocate_backups(&seeded.backups_dir, &new_dir);

        // Restore write access before any assertion can panic, so the temp dir still cleans up.
        fs::set_permissions(&new_dir, Permissions::from_mode(0o700)).unwrap();

        assert!(
            result.is_err(),
            "a copy that cannot be written must be rejected"
        );
        assert!(
            seeded.backups_dir.join(&file_name).exists(),
            "the source snapshot must survive a failed relocation"
        );
        assert!(
            !new_dir.join(&file_name).exists(),
            "a copy that never completed must not be left behind at the destination"
        );
    }

    #[test]
    fn test_retire_old_backups_preserves_unverified_late_arriving_and_unrelated_files() {
        let seeded = seed("retire-safe");
        let existing_name = list_snapshots(&seeded.backups_dir).unwrap()[0]
            .file_name
            .clone();
        let new_dir = seeded._dir.path().join("dest-backups");

        assert!(copy_backups_for_move(&seeded.backups_dir, &new_dir).unwrap());

        // Simulate a late-arriving snapshot in old_dir that was never copied to new_dir,
        // plus an unrelated user file in old_dir.
        let late_snap = "backup-2099-01-01T00-00-00Z-manual.db";
        fs::write(seeded.backups_dir.join(late_snap), b"late-snapshot-bytes").unwrap();
        fs::write(seeded.backups_dir.join("keep-me.txt"), b"unrelated").unwrap();

        retire_old_backups(&seeded.backups_dir, &new_dir);

        // Verified snapshot was retired; unverified late snapshot and unrelated file survive.
        assert!(!seeded.backups_dir.join(&existing_name).exists());
        assert!(new_dir.join(&existing_name).exists());
        assert_eq!(
            fs::read(seeded.backups_dir.join(late_snap)).unwrap(),
            b"late-snapshot-bytes",
            "late-arriving unverified snapshot must NOT be deleted"
        );
        assert_eq!(
            fs::read(seeded.backups_dir.join("keep-me.txt")).unwrap(),
            b"unrelated",
            "unrelated file in old backup dir must NOT be deleted"
        );
    }

    #[test]
    fn test_strict_list_snapshot_files_rejects_non_regular_snapshot_entry() {
        let dir = tempfile::TempDir::new().unwrap();
        let old_dir = dir.path().join("old");
        let new_dir = dir.path().join("new");
        fs::create_dir_all(old_dir.join("backup-2026-01-01T00-00-00Z-manual.db")).unwrap();

        let err = copy_backups_for_move(&old_dir, &new_dir).unwrap_err();
        assert!(err.contains("not a regular file"));
    }
}
