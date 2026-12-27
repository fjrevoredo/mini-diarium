use super::{journal_key, FsSnapshotStore, SnapshotStore, MANIFEST_FILE};
use std::{collections::HashSet, fs, path::Path};

fn real_dir(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_dir() && !meta.is_symlink()
}

#[derive(Default, Debug, serde::Serialize)]
pub struct DeleteSummary {
    pub deleted: usize,
    pub failed: usize,
}
impl DeleteSummary {
    fn require_complete(self) -> Result<(), String> {
        if self.failed > 0 {
            Err("Some backups could not be deleted".into())
        } else {
            Ok(())
        }
    }
}
/// Delete only engine-owned files. Leave the manifest intact on partial failure
/// so reconciliation can recover the surviving files with their original triggers.
pub fn clear_snapshots(dir: &Path) -> Result<DeleteSummary, String> {
    if !dir.try_exists().map_err(|_| "Cannot read backups")? {
        return Ok(DeleteSummary::default());
    }
    if !real_dir(dir) || !dir.parent().is_some_and(real_dir) {
        return Err("Invalid backup directory".into());
    }
    let store = FsSnapshotStore::new(dir);
    let mut count = 0;
    for file in store.list()? {
        if store.delete(&file.file_name).is_ok() {
            count += 1;
        }
    }
    let failed = store.list()?.len();
    if failed > 0 {
        return Ok(DeleteSummary {
            deleted: count,
            failed,
        });
    }
    store.sweep_temp_files()?;
    for name in [MANIFEST_FILE, "manifest.json.tmp"] {
        if let Err(e) = fs::remove_file(dir.join(name)) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err("Cannot remove backup manifest".into());
            }
        }
    }
    let _ = fs::remove_dir(dir);
    Ok(DeleteSummary {
        deleted: count,
        failed: 0,
    })
}

pub(super) fn live_keys(app: &Path) -> Result<HashSet<String>, String> {
    crate::config::strict_journals(app)?
        .iter()
        .map(|j| journal_key(Some(&j.id)))
        .collect()
}

pub fn remove_safety_copies(app: &Path, id: &str) -> Result<(), String> {
    let key = journal_key(Some(id))?;
    if live_keys(app)?.contains(&key) {
        return Err("Journal still registered".into());
    }
    clear_snapshots(&app.join("safety").join(key))?.require_complete()?;
    Ok(())
}

fn all_snapshots_expired(path: &Path, cutoff: chrono::DateTime<chrono::Utc>) -> bool {
    let Ok(files) = FsSnapshotStore::new(path).list() else {
        return false;
    };
    !files.is_empty()
        && files.iter().all(|f| {
            let p = path.join(&f.file_name);
            fs::symlink_metadata(p).is_ok_and(|m| {
                m.is_file()
                    && m.modified()
                        .is_ok_and(|t| chrono::DateTime::<chrono::Utc>::from(t) < cutoff)
            }) && super::store::parse_snapshot_timestamp(&f.file_name).is_some_and(|t| t < cutoff)
        })
}

pub fn clean_orphans(app: &Path, now: chrono::DateTime<chrono::Utc>) -> Result<(), String> {
    let live = live_keys(app)?;
    let root = app.join("safety");
    if live.is_empty() || !real_dir(&root) {
        return Ok(());
    }
    let Some(cutoff) = now.checked_sub_months(chrono::Months::new(12)) else {
        return Ok(());
    };
    let mut failed = false;
    for entry in fs::read_dir(root)
        .map_err(|_| "Cannot read safety directory")?
        .flatten()
    {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // The on-disk spelling may differ on case-insensitive filesystems.
        let name = name.to_ascii_lowercase();
        let path = entry.path();
        if name == "unregistered" || live.contains(&name) || !real_dir(&path) {
            continue;
        }
        if !all_snapshots_expired(&path, cutoff) {
            continue;
        }
        let current = live_keys(app)?;
        if !current.is_empty() && !current.contains(&name) {
            failed |= clear_snapshots(&path)
                .and_then(DeleteSummary::require_complete)
                .is_err();
        }
    }
    if failed {
        return Err("Some orphaned backups could not be deleted".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clear_keeps_unrelated_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("user");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("notes.txt"), "keep").unwrap();
        fs::write(dir.join("backup-20260101-010101.db"), "snapshot").unwrap();
        assert_eq!(clear_snapshots(&dir).unwrap().deleted, 1);
        assert!(dir.join("notes.txt").exists());
    }
    #[test]
    fn orphan_cleanup_preserves_live_encoded_and_unregistered_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path();
        let active = journal_key(Some("A/B")).unwrap();
        let snapshot = |name: &str| {
            app.join("safety")
                .join(name)
                .join("backup-2020-01-01-00h00m00.db")
        };
        for name in [
            &active.to_ascii_uppercase(),
            "UNREGISTERED",
            "orphan",
            "remove",
        ] {
            let file = snapshot(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"fixture").unwrap();
        }
        fs::write(
            app.join("config.json"),
            r#"{"journals":[{"id":"A/B","name":"Test","path":"."}]}"#,
        )
        .unwrap();
        assert!(remove_safety_copies(app, "A/B").is_err());
        remove_safety_copies(app, "remove").unwrap();
        assert!(!snapshot("remove").exists());
        let now = chrono::Utc::now();
        clean_orphans(app, now + chrono::Duration::days(360)).unwrap();
        assert!(snapshot("orphan").exists());
        clean_orphans(app, now + chrono::Duration::days(370)).unwrap();
        assert!(!snapshot("orphan").exists());
        assert!(snapshot(&active.to_ascii_uppercase()).exists());
        assert!(snapshot("UNREGISTERED").exists());
    }
    #[test]
    #[cfg(unix)]
    fn clearing_a_link_does_not_follow_it() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        fs::create_dir(&target).unwrap();
        let file = target.join("backup-2020-01-01-00h00m00.db");
        fs::write(&file, b"fixture").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(clear_snapshots(&link).is_err());
        assert!(file.exists());
    }
    #[test]
    fn cleanup_requires_valid_registration() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("config.json"), "{").unwrap();
        assert!(clean_orphans(tmp.path(), chrono::Utc::now()).is_err());
    }
}
