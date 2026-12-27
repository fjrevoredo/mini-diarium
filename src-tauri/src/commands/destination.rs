//! Refuses to write a file over journal data.

use super::auth::DiaryState;
use std::io::Read;
use std::path::{absolute, Component, Path, PathBuf};

const ERR_PROTECTED: &str = "This location is used by the journal and cannot be overwritten";
const ERR_UNRESOLVED: &str = "Failed to open the destination folder";
const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

/// Whether an existing file at `path` is a SQLite database (a journal, a backup snapshot).
fn is_sqlite_file(path: &Path) -> bool {
    let mut header = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .map(|_| header == SQLITE_HEADER)
        .unwrap_or(false)
}

/// The place that an absolute `path` names after all links, also when its last parts do not
/// exist yet.
fn resolve(path: &Path) -> Result<PathBuf, String> {
    for existing in path.ancestors() {
        if let Ok(resolved) = existing.canonicalize() {
            if existing == path {
                // An empty `join` would add a separator to the name of the file.
                return Ok(resolved);
            }
            let missing = path.strip_prefix(existing).map_err(|_| ERR_UNRESOLVED)?;
            // `..` after a missing folder has no certain meaning.
            if missing
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            {
                return Err(ERR_UNRESOLVED.to_string());
            }
            return Ok(resolved.join(missing));
        }
        // A write through a link without a target creates the target, which is not known here.
        if existing.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err(ERR_UNRESOLVED.to_string());
        }
    }
    // Some virtual drives cannot resolve any path.
    Ok(path.to_owned())
}

/// The names of one file: with the links of its folder resolved, and with its own link too.
fn names(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut names = vec![resolve(path)?];
    if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
        let in_folder = resolve(folder)?.join(name);
        if in_folder != names[0] {
            names.push(in_folder);
        }
    }
    Ok(names)
}

/// Lower-cased: a false match only refuses a write, a missed one could overwrite the journal,
/// so this is the safe side on every system.
fn lower(path: &Path) -> PathBuf {
    path.to_string_lossy().to_lowercase().into()
}

/// Refuses destinations where a write would destroy journal data: any existing SQLite
/// database (the open journal, another journal, a snapshot), the SQLite side files of the open
/// journal, every backups folder, and `config.json`. The "replace?" question of the save
/// dialog is not enough: an attachment named `diary.db` saved into the journal folder would
/// replace the journal.
///
/// The spelling of the path and links in it make no difference, and the protected places do
/// not have to exist.
pub(super) fn ensure_safe_destination(dest: &Path, state: &DiaryState) -> Result<(), String> {
    let app = &state.app_data_dir;
    let dest = absolute(dest).map_err(|_| ERR_UNRESOLVED)?;
    if names_a_stream(&dest) {
        return Err(ERR_UNRESOLVED.to_string());
    }
    // The selected backup folder comes first, because the other checks read the destination,
    // and that folder can be a disconnected share.
    if is_backup_store(app, &dest) || is_sqlite_file(&dest) {
        return Err(ERR_PROTECTED.to_string());
    }
    let dest = names(&dest)?;
    if dest.iter().any(|name| is_backup_store(app, name))
        || is_protected_journal_target(&dest, state)?
    {
        return Err(ERR_PROTECTED.to_string());
    }
    Ok(())
}

fn is_protected_journal_target(dest: &[PathBuf], state: &DiaryState) -> Result<bool, String> {
    Ok(is_journal_place(dest, state)? || matches_protected_file_identity(dest, state)?)
}

/// Compares the OS file identity (Windows volume + file ID, Unix device + inode) of any
/// existing destination path against protected journal files, catching hard links and aliases
/// even when the destination uses an innocuous name such as `report.pdf`.
///
/// Fails closed if an existing destination or protected file cannot have its identity verified.
fn matches_protected_file_identity(dest: &[PathBuf], state: &DiaryState) -> Result<bool, String> {
    let mut dest_ids = Vec::new();
    for p in dest {
        match std::fs::symlink_metadata(p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(ERR_PROTECTED.to_string()),
            Ok(_) => {
                let id =
                    crate::fs_publish::file_identity(p).map_err(|_| ERR_PROTECTED.to_string())?;
                dest_ids.push(id);
            }
        }
    }
    if dest_ids.is_empty() {
        return Ok(false);
    }

    let paths = state.paths()?;
    let mut protected_files = vec![
        state.app_data_dir.join("config.json"),
        paths.db_path.clone(),
        paths.user_backups.join("manifest.json"),
    ];
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side = paths.db_path.clone().into_os_string();
        side.push(suffix);
        protected_files.push(side.into());
    }

    for protected in protected_files {
        match std::fs::symlink_metadata(&protected) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(ERR_PROTECTED.to_string()),
            Ok(_) => {
                let pid = crate::fs_publish::file_identity(&protected)
                    .map_err(|_| ERR_PROTECTED.to_string())?;
                if dest_ids.contains(&pid) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// On Windows, `diary.db:name` is a part of the file `diary.db`.
fn names_a_stream(path: &Path) -> bool {
    let has_colon = |part: Component| matches!(part, Component::Normal(name) if name.to_string_lossy().contains(':'));
    cfg!(windows) && path.components().any(has_colon)
}

fn is_backup_store(app: &Path, path: &Path) -> bool {
    crate::backup::is_external_location(app, path) || crate::backup::is_safety_location(app, path)
}

/// Whether one of the names is `config.json`, a file of the open journal, or in its backups
/// folder.
fn is_journal_place(dest: &[PathBuf], state: &DiaryState) -> Result<bool, String> {
    let paths = state.paths()?;
    let mut files = protected_names(&state.app_data_dir.join("config.json"));
    for journal in protected_names(&paths.db_path) {
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut name = journal.clone().into_os_string();
            name.push(suffix);
            files.push(name.into());
        }
        files.push(journal);
    }
    let folders = protected_names(&paths.user_backups);
    let dest: Vec<_> = dest.iter().map(|name| lower(name)).collect();
    Ok(dest
        .iter()
        .any(|name| files.contains(name) || folders.iter().any(|folder| name.starts_with(folder))))
}

fn protected_names(path: &Path) -> Vec<PathBuf> {
    let path = absolute(path).unwrap_or_else(|_| path.to_owned());
    let names = names(&path).unwrap_or_else(|_| vec![path]);
    names.iter().map(|name| lower(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture {
        dir: tempfile::TempDir,
        state: DiaryState,
    }

    /// The folder `app` holds the journal, and `backups` does not exist yet.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir(&app).unwrap();
        let state = DiaryState::new(app.join("diary.db"), app.join("backups"), app);
        Fixture { dir, state }
    }

    impl Fixture {
        fn check(&self, path: impl AsRef<Path>) -> Result<(), String> {
            ensure_safe_destination(&self.dir.path().join(path), &self.state)
        }

        fn assert_protected(&self, path: impl AsRef<Path>) {
            let path = path.as_ref();
            assert_eq!(self.check(path).unwrap_err(), ERR_PROTECTED, "{path:?}");
        }
    }

    /// A folder link. On Windows a junction, because it needs no privilege.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd.exe")
                .args(["/c", "mklink", "/J"])
                // It reads `/` as the start of an option.
                .args([link, target].map(|path| path.to_string_lossy().replace('/', "\\")))
                .output()
                .unwrap();
            assert!(made.status.success());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[test]
    fn the_side_files_of_the_real_journal_get_their_correct_names() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("diary.db");
        fs::write(&journal, b"").unwrap();
        for name in names(&journal).unwrap() {
            assert!(name.to_string_lossy().ends_with("diary.db"), "{name:?}");
        }
    }

    #[test]
    fn journal_files_are_protected_also_when_they_do_not_exist() {
        let f = fixture();
        for name in [
            "diary.db",
            "DIARY.DB",
            "diary.db-wal",
            "diary.db-shm",
            "diary.db-journal",
            "config.json",
            "safety",
            "safety/new.txt",
            "../app/diary.db",
            "./config.json",
        ] {
            f.assert_protected(Path::new("app").join(name));
        }
        f.check("app/export.json").unwrap();
        f.check("export.json").unwrap();
    }

    #[test]
    fn another_journal_is_protected() {
        let f = fixture();
        fs::write(f.dir.path().join("other"), b"SQLite format 3\0pages").unwrap();
        f.assert_protected("other");
    }

    #[test]
    fn the_backups_folder_is_protected_at_every_depth() {
        let f = fixture();
        for made in [false, true] {
            if made {
                fs::create_dir(f.dir.path().join("app/backups")).unwrap();
            }
            for name in ["backups", "backups/a.json", "Backups/missing/deep/a.json"] {
                f.assert_protected(Path::new("app").join(name));
            }
        }
        f.check("app/backups-2/a.json").unwrap();
    }

    #[test]
    fn a_relative_path_is_compared_with_the_same_place() {
        let f = fixture();
        let here = std::env::current_dir().unwrap();
        let state = DiaryState::new(
            here.join("not-made.db"),
            here.join("not-made-backups"),
            f.dir.path().to_owned(),
        );
        for name in ["not-made.db", "./not-made.db", "not-made-backups/a/b.json"] {
            let result = ensure_safe_destination(Path::new(name), &state);
            assert_eq!(result.unwrap_err(), ERR_PROTECTED, "{name}");
        }
        ensure_safe_destination(Path::new("not-made.json"), &state).unwrap();
    }

    #[test]
    fn a_folder_link_does_not_hide_the_place() {
        let f = fixture();
        let root = f.dir.path();
        fs::create_dir(root.join("app/backups")).unwrap();
        link_folder(&root.join("app"), &root.join("to-app"));
        link_folder(&root.join("app/backups"), &root.join("assets"));
        f.assert_protected("to-app/diary.db-wal");
        f.assert_protected("to-app/config.json");
        f.assert_protected("assets/picture.png");
        f.assert_protected("assets");
        f.check("to-app/export.json").unwrap();
    }

    #[test]
    fn a_link_without_a_target_is_refused() {
        let f = fixture();
        let root = f.dir.path();
        fs::create_dir(root.join("gone")).unwrap();
        link_folder(&root.join("gone"), &root.join("link"));
        fs::remove_dir(root.join("gone")).unwrap();
        assert_eq!(f.check("link/a.json").unwrap_err(), ERR_UNRESOLVED);
    }

    #[cfg(windows)]
    #[test]
    fn windows_spellings_of_the_same_file_are_protected() {
        let f = fixture();
        for name in ["diary.db.", "diary.db ", "backups./a.json"] {
            f.assert_protected(Path::new("app").join(name));
        }
        let verbatim = f.dir.path().canonicalize().unwrap();
        f.assert_protected(verbatim.join("app").join("diary.db-wal"));
        for name in ["config.json:x", "diary.db-wal::$DATA"] {
            let result = f.check(Path::new("app").join(name));
            assert_eq!(result.unwrap_err(), ERR_UNRESOLVED, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_protected_file_is_refused() {
        let f = fixture();
        let root = f.dir.path();
        fs::write(root.join("app/config.json"), "{}").unwrap();
        std::os::unix::fs::symlink(root.join("app/config.json"), root.join("link")).unwrap();
        f.assert_protected("link");
        assert!(f.check("missing/../app/config.json").is_err());
    }

    #[test]
    fn a_hard_link_to_config_json_with_pdf_name_is_refused() {
        let f = fixture();
        let cfg = f.dir.path().join("app/config.json");
        fs::write(&cfg, b"{\"journals\":[]}").unwrap();
        let alias = f.dir.path().join("innocent-report.pdf");
        fs::hard_link(&cfg, &alias).unwrap();
        f.assert_protected("innocent-report.pdf");
    }
}
