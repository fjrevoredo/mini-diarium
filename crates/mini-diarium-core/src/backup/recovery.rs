//! Turning a backup file into a new journal file.
//!
//! The user can have only a backup: the journal is gone, or it is on a lost device. The
//! source file is copied to app data first, and only the copy is opened, because SQLite can
//! change a file or leave side files next to it. The source is never written.
//!
//! The result is an ordinary journal file. It is not registered and not unlocked here.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use zeroize::Zeroizing;

use super::external::io::{copy_verified, is_plain_file, rename_new, temp_name, TempGuard};
use super::external::{CopyStatus, StagedSnapshot, StoreIo};
use super::{open_snapshot_readonly, store, SnapshotCredential};
use crate::db::queries::db_settings::get_db_setting_conn;
use crate::db::schema::compat::ensure_backup_readable;
use crate::db::schema::open_connection_readonly;

const MAX_BACKUP_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";

pub const ERR_NOT_A_BACKUP: &str = "This file is not a journal backup";
pub const ERR_BACKUP_TOO_LARGE: &str = "This file is too large for a journal backup";
pub const ERR_BACKUP_DAMAGED: &str = "This backup file is damaged";
pub const ERR_NO_WAY_IN: &str = "This backup has no password and no key file";
pub const ERR_OTHER_DEVICE: &str =
    "This backup opens only on the device that made it, and this device has no key for it";
pub const ERR_TARGET_EXISTS: &str = "A file with this name already exists in the folder";
const ERR_NOT_READABLE: &str = "The backup file cannot be read";
const ERR_NOT_WRITABLE: &str = "The journal cannot be saved in this folder";

/// What the user sees before the recovery. No path, no label and no key.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RecoveryInfo {
    /// When the backup was made, from its name or its file date.
    pub created_at: Option<DateTime<Utc>>,
    /// The sign-in types that open the journal: `password`, `keypair` or `auto`.
    pub sign_in_types: Vec<String>,
    /// Every registered sign-in method is necessary to open the journal.
    pub require_all_auth: bool,
}

/// A checked copy of a backup in app data. The copy goes away on drop.
pub struct PreparedRecovery {
    staged: StagedSnapshot,
    info: RecoveryInfo,
    local_key: Option<Zeroizing<String>>,
}

impl PreparedRecovery {
    pub fn info(&self) -> &RecoveryInfo {
        &self.info
    }

    /// The key of this device that opens a journal without a password, as `config.json`
    /// stores it. Only for the new registration: never for a message or an IPC result.
    pub fn local_key(&self) -> Option<&str> {
        self.local_key.as_ref().map(|k| k.as_str())
    }
}

/// A copy of a backup in app data that is not checked yet.
pub struct StagedRecovery {
    staged: StagedSnapshot,
    created_at: Option<DateTime<Utc>>,
}

/// Copies `source` to app data. The only step that reads the source, which can be on a slow
/// drive.
pub fn stage_recovery(
    app: &Path,
    source: &Path,
    io: &dyn StoreIo,
) -> Result<StagedRecovery, String> {
    check_source(source)?;
    let staged = StagedSnapshot::copy(
        &app.join(super::external::staged::STAGING_DIR),
        source,
        "recovery.db",
        io,
    )
    .map_err(|e| match CopyStatus::from(e) {
        status @ (CopyStatus::Full | CopyStatus::Cancelled) => status.message(),
        CopyStatus::Corrupt => ERR_BACKUP_DAMAGED,
        _ => ERR_NOT_READABLE,
    })?;

    let created_at = source
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(store::parse_snapshot_timestamp)
        .or_else(|| fs::metadata(source).ok()?.modified().ok().map(Into::into));
    Ok(StagedRecovery { staged, created_at })
}

impl StagedRecovery {
    /// Checks that the copy is a journal this app can open. Local, but slow for a large file.
    pub fn check(self, app: &Path) -> Result<PreparedRecovery, String> {
        let path = self.staged.path();
        let (sign_in_types, require_all_auth) = check_journal(&path)?;
        let local_key = if sign_in_types == ["auto"] {
            Some(find_local_key(app, &path).ok_or(ERR_OTHER_DEVICE)?)
        } else {
            None
        };
        Ok(PreparedRecovery {
            staged: self.staged,
            info: RecoveryInfo {
                created_at: self.created_at,
                sign_in_types,
                require_all_auth,
            },
            local_key,
        })
    }
}

fn check_source(source: &Path) -> Result<(), String> {
    let meta = fs::metadata(source).map_err(|_| ERR_NOT_READABLE)?;
    let is_db = source
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("db"));
    if !meta.is_file() || !is_db {
        return Err(ERR_NOT_A_BACKUP.into());
    }
    if meta.len() > MAX_BACKUP_BYTES {
        return Err(ERR_BACKUP_TOO_LARGE.into());
    }
    let mut header = [0u8; 16];
    let mut file = File::open(source).map_err(|_| ERR_NOT_READABLE)?;
    match file.read_exact(&mut header) {
        Ok(()) if header == *SQLITE_HEADER => Ok(()),
        Err(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => Err(ERR_NOT_READABLE.into()),
        _ => Err(ERR_NOT_A_BACKUP.into()),
    }
}

/// Returns the sign-in types and the "all methods" rule of a staged copy.
fn check_journal(path: &Path) -> Result<(Vec<String>, bool), String> {
    let conn = open_connection_readonly(path).map_err(|_| ERR_BACKUP_DAMAGED)?;
    let intact: String = conn
        .query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))
        .map_err(|_| ERR_BACKUP_DAMAGED)?;
    if intact != "ok" {
        return Err(ERR_BACKUP_DAMAGED.into());
    }
    let version: i32 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |row| {
            row.get(0)
        })
        .map_err(|_| ERR_NOT_A_BACKUP)?;
    ensure_backup_readable(&conn)?;
    conn.query_row("SELECT COUNT(*) FROM entries", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(|_| ERR_NOT_A_BACKUP)?;

    // Before version 3 the password is in the `metadata` table, and the unlock migrates it.
    if version < 3 {
        conn.query_row("SELECT COUNT(*) FROM metadata", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|_| ERR_NOT_A_BACKUP)?;
        return Ok((vec!["password".into()], false));
    }
    let types = conn
        .prepare("SELECT DISTINCT type FROM auth_slots ORDER BY type")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| ERR_NOT_A_BACKUP)?;
    if types.is_empty() {
        return Err(ERR_NO_WAY_IN.into());
    }
    let all = get_db_setting_conn(&conn, "require_all_auth").is_some_and(|v| v == "true");
    Ok((types, all))
}

/// Tries the device keys of the registered journals on a copy that has no other sign-in.
fn find_local_key(app: &Path, path: &Path) -> Option<Zeroizing<String>> {
    let journals = crate::config::strict_journals(app).ok()?;
    let keys: Vec<Zeroizing<String>> = journals
        .into_iter()
        .filter_map(|j| j.auto_key.map(Zeroizing::new))
        .collect();
    keys.into_iter().find(|text| {
        let mut key = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(text.as_str(), key.as_mut()).is_ok()
            && open_snapshot_readonly(path, SnapshotCredential::AutoKey(*key)).is_ok()
    })
}

/// Writes the prepared journal to `folder/filename`. Never replaces a file.
pub fn publish_recovery(
    prepared: &PreparedRecovery,
    folder: &Path,
    filename: &str,
    io: &dyn StoreIo,
) -> Result<PathBuf, String> {
    let (target, _) = crate::config::journal_db_paths(folder, Some(filename))?;
    if target.exists() {
        return Err(ERR_TARGET_EXISTS.into());
    }
    let text = |e: std::io::Error| match CopyStatus::from(e) {
        status @ (CopyStatus::Full | CopyStatus::Cancelled | CopyStatus::Corrupt) => {
            status.message()
        }
        _ => ERR_NOT_WRITABLE,
    };
    let temp = folder.join(temp_name());
    let print = copy_verified(&prepared.staged.path(), &temp, io).map_err(text)?;
    let guard = TempGuard::new(temp.clone());
    if print.sha256 != prepared.staged.sha256 || !is_plain_file(&temp).unwrap_or(false) {
        return Err(CopyStatus::Corrupt.into());
    }
    if io.cancelled() {
        return Err(CopyStatus::Cancelled.into());
    }
    rename_new(&temp, &target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            ERR_TARGET_EXISTS
        } else {
            text(e)
        }
    })?;
    guard.keep();
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::super::external::RealIo;
    use super::*;
    use crate::config::{save_journals, JournalConfig};
    use crate::db::{create_database, create_database_auto, open_database, set_db_setting};

    struct Fixture {
        tmp: tempfile::TempDir,
        app: PathBuf,
        source: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let app = tmp.path().join("app");
            fs::create_dir(&app).unwrap();
            let source = tmp.path().join("backup-2024-05-01-10h00m00.db");
            Self { tmp, app, source }
        }

        fn with_password() -> Self {
            let f = Self::new();
            drop(create_database(&f.source, "pw".into()).unwrap());
            f
        }

        fn prepare(&self) -> Result<PreparedRecovery, String> {
            stage_recovery(&self.app, &self.source, &RealIo)?.check(&self.app)
        }

        fn error(&self) -> String {
            let error = self.prepare().err().expect("accepted");
            let staging = self.app.join("staging");
            let left = fs::read_dir(staging).map_or(0, |d| d.count());
            assert_eq!(left, 0, "a refused file leaves no copy");
            error
        }

        fn sql(&self, sql: &str) {
            rusqlite::Connection::open(&self.source)
                .unwrap()
                .execute_batch(sql)
                .unwrap();
        }

        fn register_key(&self, key: Option<[u8; 32]>) {
            let journal = JournalConfig {
                id: "abc1".into(),
                name: "Test".into(),
                path: self.tmp.path().to_str().unwrap().into(),
                db_filename: None,
                backups_folder: None,
                user_backups_dir: None,
                user_backups_enabled: None,
                require_all_auth: None,
                auto_key: key.map(hex::encode),
            };
            save_journals(&self.app, &[journal], "abc1").unwrap();
        }
    }

    #[test]
    fn a_backup_becomes_a_new_journal_and_the_source_stays_unchanged() {
        let f = Fixture::with_password();
        let before = fs::read(&f.source).unwrap();
        let prepared = f.prepare().unwrap();
        let info = prepared.info();
        assert_eq!(info.sign_in_types, ["password"]);
        assert!(!info.require_all_auth && info.created_at.is_some());
        assert!(prepared.local_key().is_none());

        let folder = f.tmp.path().join("new");
        fs::create_dir(&folder).unwrap();
        let path = publish_recovery(&prepared, &folder, "back.db", &RealIo).unwrap();
        assert_eq!(path, folder.join("back.db"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        drop(prepared);
        assert_eq!(fs::read_dir(f.app.join("staging")).unwrap().count(), 0);
        let safety = crate::backup::safety_backups_dir(&f.app, None).unwrap();
        open_database(&path, "pw".into(), &safety).unwrap();
        assert_eq!(fs::read(&f.source).unwrap(), before);
    }

    #[test]
    fn an_existing_target_is_never_replaced() {
        let f = Fixture::with_password();
        let prepared = f.prepare().unwrap();
        let target = f.tmp.path().join("diary.db");
        fs::write(&target, "mine").unwrap();
        let result = publish_recovery(&prepared, f.tmp.path(), "diary.db", &RealIo);
        assert_eq!(result.unwrap_err(), ERR_TARGET_EXISTS);
        assert_eq!(fs::read(&target).unwrap(), b"mine");
        assert!(publish_recovery(&prepared, f.tmp.path(), "../x.db", &RealIo).is_err());
    }

    #[test]
    fn a_file_that_is_no_journal_is_refused() {
        let mut f = Fixture::new();
        fs::write(&f.source, "text").unwrap();
        assert_eq!(f.error(), ERR_NOT_A_BACKUP);
        fs::write(&f.source, "long text without a database header").unwrap();
        assert_eq!(f.error(), ERR_NOT_A_BACKUP);
        fs::remove_file(&f.source).unwrap();
        assert_eq!(f.error(), ERR_NOT_READABLE);
        f.sql("CREATE TABLE other (id INTEGER)");
        assert_eq!(f.error(), ERR_NOT_A_BACKUP);
        let renamed = f.source.with_extension("txt");
        fs::rename(&f.source, &renamed).unwrap();
        f.source = renamed;
        assert_eq!(f.error(), ERR_NOT_A_BACKUP);
        f.source = f.tmp.path().to_owned();
        assert_eq!(f.error(), ERR_NOT_A_BACKUP);
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let f = Fixture::with_password();
        let mut bytes = fs::read(&f.source).unwrap();
        let half = bytes.len() / 2;
        bytes[4096..half].fill(0xAA);
        fs::write(&f.source, bytes).unwrap();
        assert_eq!(f.error(), ERR_BACKUP_DAMAGED);
    }

    #[test]
    fn a_file_that_is_too_large_is_refused_before_the_copy() {
        let f = Fixture::with_password();
        let file = fs::OpenOptions::new().write(true).open(&f.source).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(&f.source)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap()
            .success());
        file.set_len(MAX_BACKUP_BYTES + 1).unwrap();
        drop(file);
        assert_eq!(f.error(), ERR_BACKUP_TOO_LARGE);
    }

    #[test]
    fn a_newer_format_is_refused() {
        let f = Fixture::with_password();
        f.sql("UPDATE schema_version SET version = 999");
        assert_eq!(f.error(), crate::db::schema::compat::BACKUP_TOO_NEW);
    }

    #[test]
    fn a_legacy_file_asks_for_a_password() {
        for version in [1, 2] {
            let f = Fixture::new();
            legacy_file(&f.source, version);
            let prepared = f.prepare().unwrap();
            assert_eq!(prepared.info().sign_in_types, ["password"]);
        }
    }

    fn legacy_file(path: &Path, version: i32) {
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch(&format!(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
                 INSERT INTO schema_version VALUES ({version});
                 CREATE TABLE metadata (key TEXT PRIMARY KEY, value BLOB);
                 CREATE TABLE entries (date TEXT PRIMARY KEY);"
            ))
            .unwrap();
    }

    #[test]
    fn a_file_without_a_way_to_sign_in_is_refused() {
        let f = Fixture::with_password();
        f.sql("DELETE FROM auth_slots");
        assert_eq!(f.error(), ERR_NO_WAY_IN);
    }

    #[test]
    fn a_local_only_backup_needs_the_key_of_this_device() {
        let f = Fixture::new();
        drop(create_database_auto(&f.source, &[7; 32]).unwrap());
        assert_eq!(f.error(), ERR_OTHER_DEVICE);
        f.register_key(Some([8; 32]));
        assert_eq!(f.error(), ERR_OTHER_DEVICE);
        f.register_key(None);
        assert_eq!(f.error(), ERR_OTHER_DEVICE);
        f.register_key(Some([7; 32]));
        let prepared = f.prepare().unwrap();
        assert_eq!(prepared.local_key(), Some(hex::encode([7; 32]).as_str()));
        assert_eq!(prepared.info().sign_in_types, ["auto"]);
        let shown = serde_json::to_string(prepared.info()).unwrap();
        assert!(!shown.contains(&hex::encode([7; 32])));
    }

    #[test]
    fn a_password_beside_the_device_key_means_no_device_key() {
        let f = Fixture::new();
        let db = create_database_auto(&f.source, &[7; 32]).unwrap();
        crate::auth::add_password_slot(&db, "Password", "pw").unwrap();
        drop(db);
        f.register_key(Some([7; 32]));
        let prepared = f.prepare().unwrap();
        assert_eq!(prepared.info().sign_in_types, ["auto", "password"]);
        assert!(prepared.local_key().is_none());
    }

    #[test]
    fn the_all_methods_rule_is_reported() {
        let f = Fixture::new();
        let db = create_database(&f.source, "pw".into()).unwrap();
        set_db_setting(&db, "require_all_auth", "true").unwrap();
        drop(db);
        assert!(f.prepare().unwrap().info().require_all_auth);
    }

    #[test]
    fn a_failed_write_leaves_no_partial_journal() {
        struct FailFlush;
        impl StoreIo for FailFlush {
            fn before(&self, step: super::super::external::Step) -> std::io::Result<()> {
                if step == super::super::external::Step::Flush {
                    return Err(std::io::ErrorKind::TimedOut.into());
                }
                Ok(())
            }
        }
        let f = Fixture::with_password();
        let prepared = f.prepare().unwrap();
        let folder = f.tmp.path().join("new");
        fs::create_dir(&folder).unwrap();
        assert!(publish_recovery(&prepared, &folder, "back.db", &FailFlush).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }
}
