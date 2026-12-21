//! Filesystem-backed snapshot storage — the only place in the backup engine that touches
//! `std::fs`.
//!
//! The write primitive is deliberately not a file copy. `fs::copy` of a live SQLite file
//! can capture a torn page image, produces no proof that the result is openable, and leaves
//! a half-written file that looks exactly like a good backup. Instead:
//!
//! 1. `VACUUM INTO` a `.tmp` name — SQLite builds a fresh, internally consistent database.
//! 2. `fsync` the file (and, where the platform supports it, the directory).
//! 3. `rename` into place — atomic, so a `backup-*.db` never exists in a partial state.
//! 4. Re-open the result read-only and prove it is a valid database that the live master
//!    key can still decrypt. On any failure the file is deleted and an error returned.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use log::debug;

use crate::crypto::cipher;
use crate::db::schema::open_connection_readonly;
use crate::db::DatabaseConnection;

use super::inspect::has_column;
use super::restore_entries::has_table;

/// Prefix every snapshot file carries. Unchanged from the pre-upgrade format so files
/// written by older versions are still recognised.
pub const SNAPSHOT_PREFIX: &str = "backup-";
/// Suffix every snapshot file carries.
pub(crate) const SNAPSHOT_SUFFIX: &str = ".db";
/// Prefix for in-flight writes. Never matches the listing filter, so an interrupted write
/// can never be mistaken for a snapshot.
const TEMP_PREFIX: &str = "snapshot-";
const TEMP_SUFFIX: &str = ".tmp";

/// Second-resolution timestamp format. Lexicographic order still equals chronological
/// order, which the debug dump's oldest/newest scan relies on.
const NAME_FORMAT: &str = "%Y-%m-%d-%Hh%Mm%S";
/// The pre-upgrade minute-resolution format, still parsed so legacy files are adopted.
const LEGACY_NAME_FORMAT: &str = "%Y-%m-%d-%Hh%M";

// ── Store boundary ────────────────────────────────────────────────────────────────────

/// A snapshot file as it exists on disk, before the manifest describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSnapshot {
    pub file_name: String,
    pub byte_size: u64,
}

/// The narrow boundary between the backup engine and its storage.
///
/// Kept as a trait so the policy and manifest layers stay storage-agnostic (open-core
/// constraint, `OPEN_CORE_STRATEGY.md` §8) — a future consumer can back snapshots with
/// something other than a local directory without touching retention.
pub trait SnapshotStore {
    /// Lists snapshot files present in the store. In-flight `.tmp` writes are excluded.
    fn list(&self) -> Result<Vec<StoredSnapshot>, String>;

    /// Writes a verified snapshot of `db` under `file_name`, returning its size in bytes.
    ///
    /// Either a complete, verified snapshot exists under `file_name` afterwards, or nothing
    /// does and an `Err` is returned. There is no third outcome.
    fn write(&self, db: &DatabaseConnection, file_name: &str) -> Result<u64, String>;

    /// Resolves `file_name` to a readable location, erroring if it is absent.
    fn read(&self, file_name: &str) -> Result<PathBuf, String>;

    /// Deletes `file_name`. A file that is already gone is not an error.
    fn delete(&self, file_name: &str) -> Result<(), String>;

    /// Returns the size of `file_name` in bytes.
    fn stat(&self, file_name: &str) -> Result<u64, String>;
}

/// A snapshot store backed by a local directory.
#[derive(Debug, Clone)]
pub struct FsSnapshotStore {
    dir: PathBuf,
}

impl FsSnapshotStore {
    pub fn new<P: AsRef<Path>>(dir: P) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Deletes leftover `.tmp` files from writes interrupted by a crash or a kill.
    ///
    /// Safe to call at any time: a `.tmp` name is only ever live inside a single `write`,
    /// which holds no lock across process boundaries, so any `.tmp` found at startup is by
    /// definition abandoned.
    pub fn sweep_temp_files(&self) -> Result<usize, String> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(0);
        };
        let mut swept = 0;
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with(TEMP_PREFIX)
                && name.ends_with(TEMP_SUFFIX)
                && fs::remove_file(entry.path()).is_ok()
            {
                swept += 1;
            }
        }
        Ok(swept)
    }
}

impl SnapshotStore for FsSnapshotStore {
    fn list(&self) -> Result<Vec<StoredSnapshot>, String> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            // A backups directory that does not exist yet holds no snapshots — a normal
            // first-run state, not an error.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            // Anything else is a real fault. Reporting it as "no snapshots" is how a blocked
            // backups path came to read as healthy.
            Err(e) => return Err(format!("Failed to read the backups directory: {e}")),
        };

        let mut snapshots = Vec::new();
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !is_snapshot_file_name(name) {
                continue;
            }
            snapshots.push(StoredSnapshot {
                file_name: name.to_string(),
                byte_size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
        snapshots.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Ok(snapshots)
    }

    fn write(&self, db: &DatabaseConnection, file_name: &str) -> Result<u64, String> {
        self.write_atomic(db, file_name, |path| verify_snapshot(path, db.key()))
    }

    fn read(&self, file_name: &str) -> Result<PathBuf, String> {
        if !is_snapshot_file_name(file_name) {
            return Err("Snapshot not found".to_string());
        }
        let path = self.dir.join(file_name);
        if !path.is_file() {
            return Err("Snapshot not found".to_string());
        }
        Ok(path)
    }

    fn delete(&self, file_name: &str) -> Result<(), String> {
        if !is_snapshot_file_name(file_name) {
            return Err(format!(
                "Refusing to delete a non-snapshot file: {file_name}"
            ));
        }
        let path = self.dir.join(file_name);
        match fs::remove_file(&path) {
            Ok(()) => {
                debug!("Snapshot deleted: {file_name}");
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Failed to delete snapshot: {e}")),
        }
    }

    fn stat(&self, file_name: &str) -> Result<u64, String> {
        if !is_snapshot_file_name(file_name) {
            return Err("Snapshot not found".to_string());
        }
        fs::metadata(self.dir.join(file_name))
            .map(|m| m.len())
            .map_err(|e| format!("Failed to stat snapshot: {e}"))
    }
}

impl FsSnapshotStore {
    /// The atomic write, with only the checks a pre-v3 journal can satisfy.
    ///
    /// v1/v2 journals have no `auth_slots` table and no wrapped master key, so the full
    /// [`verify_snapshot`] cannot apply to them. This keeps the atomicity guarantee — the
    /// part that stops a torn write from masquerading as a backup — and verifies only that
    /// the result opens as a database whose schema version reads.
    pub(crate) fn write_openable_only(
        &self,
        db: &DatabaseConnection,
        file_name: &str,
    ) -> Result<u64, String> {
        self.write_atomic(db, file_name, |path| {
            let conn = open_connection_readonly(path)
                .map_err(|e| format!("Snapshot verification failed to open the file: {e}"))?;
            conn.query_row("SELECT version FROM schema_version", [], |row| {
                row.get::<_, i32>(0)
            })
            .map_err(|e| format!("Snapshot verification could not read the schema version: {e}"))?;
            Ok(())
        })
    }

    /// `VACUUM INTO` a temp name → fsync → rename → `verify`, deleting everything on failure.
    fn write_atomic<F>(
        &self,
        db: &DatabaseConnection,
        file_name: &str,
        verify: F,
    ) -> Result<u64, String>
    where
        F: FnOnce(&Path) -> Result<(), String>,
    {
        if !is_snapshot_file_name(file_name) {
            return Err(format!(
                "Refusing to write invalid snapshot name: {file_name}"
            ));
        }

        fs::create_dir_all(&self.dir)
            .map_err(|e| snapshot_io_error("create backups directory", e))?;

        let final_path = self.dir.join(file_name);
        let temp_path = self
            .dir
            .join(format!("{TEMP_PREFIX}{file_name}{TEMP_SUFFIX}"));

        // `VACUUM INTO` refuses to overwrite an existing target, so a leftover temp from an
        // interrupted write would otherwise poison every subsequent attempt.
        let _ = fs::remove_file(&temp_path);

        let result = (|| -> Result<u64, String> {
            vacuum_into(db, &temp_path)?;
            fsync_file(&temp_path)?;
            fsync_dir(&self.dir);

            fs::rename(&temp_path, &final_path)
                .map_err(|e| snapshot_io_error("finalize snapshot", e))?;
            fsync_dir(&self.dir);

            verify(&final_path)?;

            fs::metadata(&final_path)
                .map(|m| m.len())
                .map_err(|e| format!("Failed to stat snapshot: {e}"))
        })();

        if result.is_err() {
            // Leave nothing behind that could be mistaken for a usable backup.
            let _ = fs::remove_file(&temp_path);
            let _ = fs::remove_file(&final_path);
        }

        result
    }
}

// ── Restore ───────────────────────────────────────────────────────────────────────────

/// Copies `source` into a private temp file beside `db_path`, touching nothing at `db_path`
/// itself.
///
/// Staging happens before anything else in the restore flow touches the backups directory:
/// the safety snapshot taken between this call and [`finalize_restore`] runs retention on
/// every call, and retention can evict the very snapshot file being restored (an older
/// snapshot losing its day-bucket slot to the new safety snapshot, for instance). Once
/// staged, eviction of the original is irrelevant — this copy is now the one that matters.
pub(crate) fn stage_restore_copy(db_path: &Path, source: &Path) -> Result<PathBuf, String> {
    let parent = db_path
        .parent()
        .ok_or_else(|| "Journal path has no parent directory".to_string())?;
    let file_name = db_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Journal path is not valid UTF-8".to_string())?;
    let temp_path = parent.join(format!("{file_name}.restoring.tmp"));

    // A leftover from a previous interrupted restore would otherwise make this copy fail.
    let _ = fs::remove_file(&temp_path);
    fs::copy(source, &temp_path).map_err(|e| snapshot_io_error("stage the restored journal", e))?;
    Ok(temp_path)
}

/// Fsyncs the staged file and atomically renames it over `db_path`.
///
/// The write-then-rename half of [`FsSnapshotStore::write_atomic`], aimed the other
/// direction: a snapshot is already a complete, valid database, so restoring is a full-file
/// swap, not a second `VACUUM INTO` pass. The caller must have already released every
/// handle to `db_path` — on Windows an open handle makes the rename fail outright
/// (`os error 32`).
pub(crate) fn finalize_restore(db_path: &Path, staged: &Path) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        fsync_file(staged)?;
        fs::rename(staged, db_path).map_err(|e| snapshot_io_error("finalize the restore", e))?;
        if let Some(parent) = db_path.parent() {
            fsync_dir(parent);
        }
        Ok(())
    })();

    if result.is_err() {
        // Leave nothing behind that could be mistaken for the journal or block a retry.
        let _ = fs::remove_file(staged);
    }

    result
}

/// Size of a file in bytes, or `None` if it cannot be read.
///
/// Lives here rather than at the call site because this module owns every `std::fs` call in
/// the backup engine.
pub(crate) fn file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).map(|m| m.len()).ok()
}

/// What the backups directory looks like on disk, as far as writing snapshots is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirState {
    /// Exists, is a directory, and can be enumerated.
    Usable,
    /// Nothing exists at this path yet — the normal first-run state. The engine creates it
    /// on the first write.
    Absent,
    /// Something exists that stops it being used: a file occupying the path or one of its
    /// parents, or a directory that cannot be read.
    Blocked,
}

/// Classifies `dir` by walking up from it to the deepest path that actually exists.
///
/// The walk is what makes this portable. A file occupying a *parent* of `dir` surfaces as
/// `NotFound` on Windows and `NotADirectory` on Unix when `dir` itself is probed, so neither
/// error kind can be trusted at the leaf; climbing until something exists finds the offending
/// file either way. It also matches the shape the app actually uses, `{journal dir}/backups/{db stem}`,
/// where the intermediate level is created by the engine too.
pub(crate) fn dir_state(dir: &Path) -> DirState {
    for (depth, ancestor) in dir.ancestors().enumerate() {
        match fs::metadata(ancestor) {
            // Nothing readable here, and no way to learn more from a deeper probe.
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return DirState::Blocked,
            // This level tells us nothing yet — keep climbing.
            Err(_) => continue,
            // A file where a directory has to be. `create_dir_all` can never get past it.
            Ok(meta) if !meta.is_dir() => return DirState::Blocked,
            // The backups directory itself exists. Enumerating it is the only honest proof
            // that it can be used.
            Ok(_) if depth == 0 => {
                return if fs::read_dir(dir).is_ok() {
                    DirState::Usable
                } else {
                    DirState::Blocked
                }
            }
            // An ancestor exists and is a directory, so the rest can still be created.
            Ok(_) => return DirState::Absent,
        }
    }
    DirState::Absent
}

// ── Naming ────────────────────────────────────────────────────────────────────────────

/// Whether `name` is a snapshot file this engine owns.
///
/// Every method that turns a caller-supplied name into a path goes through this, because
/// snapshot names reach the store from the frontend once the `backup` command group exists
/// (`delete_backup`, `verify_backup`). The prefix and suffix are the ownership test; the
/// separator and `..` rejections are what keep `dir.join(name)` inside `dir` — without them
/// `backup-../../diary.db` satisfies both affixes and escapes.
pub fn is_snapshot_file_name(name: &str) -> bool {
    name.starts_with(SNAPSHOT_PREFIX)
        && name.ends_with(SNAPSHOT_SUFFIX)
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains('\0')
}

/// Builds the snapshot file name for `at`, avoiding collisions with existing files.
///
/// Timestamps are formatted in **local** time so the name means something to the user
/// reading their backups folder; the manifest stores the authoritative UTC instant.
pub(crate) fn snapshot_file_name(dir: &Path, at: DateTime<Local>) -> String {
    snapshot_file_name_unless(at, |name| dir.join(name).exists())
}

/// [`snapshot_file_name`] with the collision test as a parameter, for a store whose files are
/// not all in one local folder.
pub(crate) fn snapshot_file_name_unless(
    at: DateTime<Local>,
    taken: impl Fn(&str) -> bool,
) -> String {
    let stamp = at.format(NAME_FORMAT).to_string();
    let base = format!("{SNAPSHOT_PREFIX}{stamp}{SNAPSHOT_SUFFIX}");
    if !taken(&base) {
        return base;
    }
    // Two snapshots inside the same second. Chronological order is undefined at this
    // resolution anyway, so a plain counter is enough to keep the names distinct.
    for n in 1..1000 {
        let candidate = format!("{SNAPSHOT_PREFIX}{stamp}-{n}{SNAPSHOT_SUFFIX}");
        if !taken(&candidate) {
            return candidate;
        }
    }
    format!(
        "{SNAPSHOT_PREFIX}{stamp}-{}{SNAPSHOT_SUFFIX}",
        at.timestamp()
    )
}

/// Recovers the creation instant of a snapshot from its file name.
///
/// Accepts both the current second-resolution form and the pre-upgrade minute-resolution
/// form, which is what makes adopting an existing backups directory possible. Names are in
/// local time, so the result is converted to UTC.
pub(crate) fn parse_snapshot_timestamp(file_name: &str) -> Option<DateTime<Utc>> {
    let stamp = file_name
        .strip_prefix(SNAPSHOT_PREFIX)?
        .strip_suffix(SNAPSHOT_SUFFIX)?;

    let parse = |s: &str| {
        NaiveDateTime::parse_from_str(s, NAME_FORMAT)
            .or_else(|_| NaiveDateTime::parse_from_str(s, LEGACY_NAME_FORMAT))
            .ok()
    };

    // Try the whole stamp first; only then treat a trailing `-N` as a collision counter,
    // since the legacy format itself ends in a `-`-separated field.
    let naive = parse(stamp).or_else(|| parse(stamp.rsplit_once('-')?.0))?;

    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.with_timezone(&Utc))
}

// ── SQLite header change counter (plan Assumption 3) ──────────────────────────────────

/// Reads the SQLite file-header change counter (bytes 24–27, big-endian) of `db_path`.
///
/// This is the deduplication signal: it increments once per write transaction and is
/// untouched by a read-only open. It **must** be read from the live database and persisted
/// in the manifest — a `VACUUM INTO` copy is a rebuilt database whose counter bears no
/// relation to the source's, so reading it back from a snapshot silently breaks dedup.
/// `test_vacuum_into_resets_the_change_counter` is the permanent guard for that.
///
/// Returns `None` for a missing or truncated file, which callers treat as "assume changed".
pub(crate) fn read_change_counter(db_path: &Path) -> Option<u32> {
    let mut file = File::open(db_path).ok()?;
    let mut header = [0u8; 28];
    file.read_exact(&mut header).ok()?;
    Some(u32::from_be_bytes([
        header[24], header[25], header[26], header[27],
    ]))
}

// ── Write primitive ───────────────────────────────────────────────────────────────────

fn snapshot_io_error(action: &str, e: std::io::Error) -> String {
    #[cfg(windows)]
    let full = matches!(e.raw_os_error(), Some(112 | 39));
    #[cfg(not(windows))]
    let full = e.raw_os_error() == Some(28);
    if full {
        "Backup disk full".into()
    } else {
        format!("Failed to {action}: {e}")
    }
}

fn vacuum_into(db: &DatabaseConnection, target: &Path) -> Result<(), String> {
    let target_str = target
        .to_str()
        .ok_or_else(|| "Backups directory path is not valid UTF-8".to_string())?;

    db.conn()
        .execute("VACUUM INTO ?1", [target_str])
        .map(|_| ())
        .map_err(|e| {
            if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
                "Backup disk full".to_string()
            } else {
                format!("Failed to write snapshot: {e}")
            }
        })
}

/// Flushes the snapshot's own bytes to stable storage.
///
/// The handle must be opened for **write**: Windows rejects `FlushFileBuffers` (what
/// `sync_all` calls) on a read-only handle with `ERROR_ACCESS_DENIED`. `pub(crate)` so
/// [`super::relocate`] can reuse it for its own stage → fsync → rename sequence instead of
/// duplicating the Windows/Unix branching.
pub(crate) fn fsync_file(path: &Path) -> Result<(), String> {
    let file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("Failed to reopen snapshot for sync: {e}"))?;
    file.sync_all()
        .map_err(|e| snapshot_io_error("sync snapshot to disk", e))
}

/// Flushes the directory entry so the rename itself survives a power loss.
///
/// Best-effort by design: only Unix lets a directory be opened as a file. On Windows
/// `File::open` on a directory fails, and NTFS metadata journaling covers the rename, so
/// there is nothing to do and nothing to report. `pub(crate)` — see [`fsync_file`].
pub(crate) fn fsync_dir(dir: &Path) {
    #[cfg(unix)]
    {
        if let Ok(handle) = File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
}

// ── Verification ──────────────────────────────────────────────────────────────────────

/// Proves a written snapshot is a usable backup, not merely a file that exists.
///
/// Three checks, cheapest first:
///
/// 1. It opens read-only as a valid SQLite database and its schema version reads.
/// 2. It carries at least one auth slot — a snapshot with none can never be unlocked.
/// 3. The live master key decrypts content inside it.
///
/// **Note on check 3.** The plan phrases this as "the master key unwraps an auth slot",
/// which is not achievable: a slot's `wrapped_key` is unwrapped *by a credential*
/// (Argon2id-derived password key, X25519 private key, or the device auto key) to *produce*
/// the master key — holding the master key does not let you reverse that. Decrypting every
/// supported encrypted value instead proves the property that actually matters, and proves
/// it against the same key the entries were written with — not just a single sample, since a
/// snapshot can be openable and pass a sample check while a later field is corrupt. A journal
/// with no encrypted content yet has nothing to check, so checks 1–2 stand alone in that case.
pub(crate) fn verify_snapshot(path: &Path, key: &cipher::Key) -> Result<(), String> {
    let conn = open_connection_readonly(path)
        .map_err(|e| format!("Snapshot verification failed to open the file: {e}"))?;

    let _version: i32 = conn
        .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
        .map_err(|e| format!("Snapshot verification could not read the schema version: {e}"))?;

    let slot_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM auth_slots", [], |row| row.get(0))
        .map_err(|e| format!("Snapshot verification could not read auth slots: {e}"))?;
    if slot_count == 0 {
        return Err(
            "Snapshot verification failed: no auth slots, the snapshot could never \
                    be unlocked"
                .to_string(),
        );
    }

    verify_key_decrypts(&conn, key)
}

/// Column matrix this verifier adapts to, mirroring the read paths in `db::queries` and
/// `backup::inspect`/`backup::restore_entries` that already handle a pre-migration snapshot:
///
/// | Column                                  | Introduced | Required? |
/// |------------------------------------------|-----------|-----------|
/// | `entries.title_encrypted`/`text_encrypted`| v1        | always (when `entries` exists) |
/// | `entries.entry_metadata_encrypted`        | v9        | when column exists and non-NULL |
/// | `entries.preview_enc`                     | v12       | when column exists and non-NULL |
/// | `tags.name_encrypted`                     | pre-v3    | when `tags` table exists |
/// | `images.data`                             | pre-v3    | when `images` table exists |
/// | `images.thumbnail_data`                   | v11       | when column exists and non-NULL |
/// | `attachments.data`                        | v14       | when `attachments` table exists |
/// | `entry_attachments.name_encrypted`        | v14       | when `entry_attachments` table exists |
/// | `entry_templates.body_encrypted`          | v16       | when `entry_templates` table exists |
/// | `entry_templates.name_encrypted`          | v16       | when `entry_templates` table exists and non-NULL |
///
/// Every encrypted value the current schema can hold is decrypted, not just a single sample —
/// a snapshot must not be marked `verified` while a later field (a second entry's text, an
/// image's bytes, a thumbnail) is silently corrupt. A structural failure (a required table
/// missing, a row that cannot be read) is a verification failure, never downgraded to the
/// empty-journal case: that case applies only when a table exists and is genuinely empty.
/// One entry row's encrypted columns, exactly as selected by the adaptive query below:
/// `(title_encrypted, text_encrypted, entry_metadata_encrypted, preview_enc)`.
type EntryVerificationRow = (Vec<u8>, Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>);

fn verify_key_decrypts(conn: &rusqlite::Connection, key: &cipher::Key) -> Result<(), String> {
    let decrypt_failed = || ERR_SNAPSHOT_KEY_MISMATCH.to_string();

    if !has_table(conn, "entries")? {
        return Err("Snapshot verification failed: the snapshot has no entries table".to_string());
    }

    let metadata_col = if has_column(conn, "entries", "entry_metadata_encrypted")? {
        "entry_metadata_encrypted"
    } else {
        "NULL"
    };
    let preview_col = if has_column(conn, "entries", "preview_enc")? {
        "preview_enc"
    } else {
        "NULL"
    };

    let entry_sql = format!(
        "SELECT title_encrypted, text_encrypted, {metadata_col}, {preview_col} FROM entries"
    );
    let mut stmt = conn
        .prepare(&entry_sql)
        .map_err(|e| format!("Snapshot verification could not read entries: {e}"))?;
    let entry_rows: Vec<EntryVerificationRow> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Vec<u8>>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, Option<Vec<u8>>>(3)?,
            ))
        })
        .map_err(|e| format!("Snapshot verification could not read entries: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Snapshot verification could not read entries: {e}"))?;

    for (title_enc, text_enc, metadata_enc, preview_enc) in &entry_rows {
        crate::format::decrypt_utf8(key, title_enc, "title").map_err(|_| decrypt_failed())?;
        crate::format::decrypt_utf8(key, text_enc, "text").map_err(|_| decrypt_failed())?;
        if let Some(enc) = metadata_enc {
            crate::format::decrypt_utf8(key, enc, "entry_metadata")
                .map_err(|_| decrypt_failed())?;
        }
        if let Some(enc) = preview_enc {
            crate::format::decrypt_utf8(key, enc, "preview").map_err(|_| decrypt_failed())?;
        }
    }

    if has_table(conn, "tags")? {
        let mut stmt = conn
            .prepare("SELECT name_encrypted FROM tags")
            .map_err(|e| format!("Snapshot verification could not read tags: {e}"))?;
        let names: Vec<Vec<u8>> = stmt
            .query_map([], |row| row.get::<_, Vec<u8>>(0))
            .map_err(|e| format!("Snapshot verification could not read tags: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Snapshot verification could not read tags: {e}"))?;
        for name_enc in &names {
            crate::format::decrypt_utf8(key, name_enc, "tag name").map_err(|_| decrypt_failed())?;
        }
    }

    if has_table(conn, "images")? {
        let thumbnail_col = if has_column(conn, "images", "thumbnail_data")? {
            "thumbnail_data"
        } else {
            "NULL"
        };
        let images_sql = format!("SELECT data, {thumbnail_col} FROM images");
        let mut stmt = conn
            .prepare(&images_sql)
            .map_err(|e| format!("Snapshot verification could not read images: {e}"))?;
        let image_rows: Vec<(Vec<u8>, Option<Vec<u8>>)> = stmt
            .query_map([], |row| {
                Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
            })
            .map_err(|e| format!("Snapshot verification could not read images: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Snapshot verification could not read images: {e}"))?;
        for (data_enc, thumbnail_enc) in &image_rows {
            crate::format::decrypt_bytes(key, data_enc, "image").map_err(|_| decrypt_failed())?;
            if let Some(enc) = thumbnail_enc {
                crate::format::decrypt_bytes(key, enc, "image thumbnail")
                    .map_err(|_| decrypt_failed())?;
            }
        }
    }

    verify_remaining_columns(conn, key)
}

/// The error of [`verify_key_decrypts`] when a value does not decrypt.
const ERR_SNAPSHOT_KEY_MISMATCH: &str =
    "Snapshot verification failed: the journal's master key does not decrypt the snapshot's content";

/// The attachment and template columns of [`verify_key_decrypts`].
fn verify_remaining_columns(conn: &rusqlite::Connection, key: &cipher::Key) -> Result<(), String> {
    for (table, sql) in [
        ("attachments", "SELECT data FROM attachments"),
        (
            "entry_attachments",
            "SELECT name_encrypted FROM entry_attachments",
        ),
        (
            "entry_templates",
            "SELECT body_encrypted FROM entry_templates",
        ),
        (
            "entry_templates",
            "SELECT name_encrypted FROM entry_templates WHERE name_encrypted IS NOT NULL",
        ),
    ] {
        if !has_table(conn, table)? {
            continue;
        }
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| format!("Snapshot verification could not read {table}: {e}"))?;
        let values: Vec<Vec<u8>> = stmt
            .query_map([], |row| row.get::<_, Vec<u8>>(0))
            .map_err(|e| format!("Snapshot verification could not read {table}: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Snapshot verification could not read {table}: {e}"))?;
        for enc in &values {
            crate::format::decrypt_bytes(key, enc, table)
                .map_err(|_| ERR_SNAPSHOT_KEY_MISMATCH.to_string())?;
        }
    }

    Ok(())
}

// ── Key-less description ──────────────────────────────────────────────────────────────

/// The descriptive fields readable from a snapshot **without** a master key.
///
/// `entries.date` and the auth-slot `type` column are plaintext — the SQLite container is
/// not encrypted, only the row *content* is — so an adopted or unverified snapshot is still
/// fully describable. This is what lets `verified: false` mean "the key has not been
/// confirmed against it", not "we do not know what is inside".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotDescription {
    pub db_schema_version: Option<i32>,
    pub entry_count: Option<i64>,
    pub entry_date_range: Option<(String, String)>,
    pub auth_slot_types: Vec<String>,
}

/// Describes a snapshot without opening it for writing and without a key.
///
/// Every failure degrades to `None`/empty rather than erroring: a snapshot too damaged to
/// describe should still be *listed*, so the user can see it exists and that something is
/// wrong with it.
pub(crate) fn describe_snapshot(path: &Path) -> SnapshotDescription {
    let Ok(conn) = open_connection_readonly(path) else {
        return SnapshotDescription::default();
    };

    let db_schema_version = conn
        .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
        .ok();

    let (entry_count, entry_date_range) = conn
        .query_row(
            "SELECT COUNT(*), MIN(date), MAX(date) FROM entries",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .map(|(count, min, max)| (Some(count), min.zip(max)))
        .unwrap_or((None, None));

    // Types only. Auth-slot *labels* are user-chosen text and must never leave the
    // snapshot (plan Privacy Decision).
    let auth_slot_types = conn
        .prepare("SELECT DISTINCT type FROM auth_slots ORDER BY type")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap_or_default();

    SnapshotDescription {
        db_schema_version,
        entry_count,
        entry_date_range,
        auth_slot_types,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_database, insert_entry, DiaryEntry};

    fn seeded_entry(date: &str, title: &str) -> DiaryEntry {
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

    /// A journal with two entries, plus the temp dir that owns it.
    fn seeded_journal(name: &str) -> (tempfile::TempDir, PathBuf, DatabaseConnection) {
        let dir = tempfile::Builder::new()
            .prefix(&format!("mini-diarium-store-{name}-"))
            .tempdir()
            .unwrap();
        let db_path = dir.path().join("diary.db");
        let db = create_database(&db_path, "test_password".to_string()).unwrap();
        insert_entry(&db, &seeded_entry("2024-01-15", "First")).unwrap();
        insert_entry(&db, &seeded_entry("2024-03-20", "Second")).unwrap();
        (dir, db_path, db)
    }

    // ── Task 1.1: the change-counter assumption, kept under permanent test ───────────

    #[test]
    fn test_change_counter_is_unchanged_by_a_read_only_open() {
        let (_dir, db_path, db) = seeded_journal("counter-readonly");
        drop(db);

        let before = read_change_counter(&db_path).unwrap();
        {
            let conn = open_connection_readonly(&db_path).unwrap();
            let _: i64 = conn
                .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
                .unwrap();
        }
        let after = read_change_counter(&db_path).unwrap();

        assert_eq!(
            before, after,
            "a read-only open must not advance the change counter, or every unlock would \
             look like a write"
        );
    }

    #[test]
    fn test_change_counter_increases_after_each_write_transaction() {
        let (_dir, db_path, db) = seeded_journal("counter-writes");

        let mut previous = read_change_counter(&db_path).unwrap();
        for i in 0..5 {
            insert_entry(&db, &seeded_entry("2024-06-01", &format!("Write {i}"))).unwrap();
            let current = read_change_counter(&db_path).unwrap();
            assert!(
                current > previous,
                "write {i} did not advance the change counter ({previous} -> {current})"
            );
            previous = current;
        }
    }

    #[test]
    fn test_vacuum_into_resets_the_change_counter() {
        // The regression guard for the single most tempting "simplification" in this
        // design: reading the dedup counter back from a snapshot instead of persisting it
        // in the manifest. A vacuumed database is *rebuilt*, not copied, so its counter
        // starts over and comparing it to the live one would skip needed snapshots.
        let (dir, db_path, db) = seeded_journal("counter-vacuum");

        let source_counter = read_change_counter(&db_path).unwrap();
        assert!(
            source_counter > 1,
            "fixture should have several writes behind it, got {source_counter}"
        );

        let copy_path = dir.path().join("vacuumed.db");
        vacuum_into(&db, &copy_path).unwrap();
        let copy_counter = read_change_counter(&copy_path).unwrap();

        assert_ne!(
            source_counter, copy_counter,
            "VACUUM INTO produced a copy whose change counter matches the source — the \
             manifest-persisted counter would no longer be required, and this test's \
             premise (plan Assumption 3) must be re-examined before relying on dedup"
        );
    }

    // ── Task 1.4: atomic, verified writes ────────────────────────────────────────────

    #[test]
    fn test_snapshot_is_verified_after_write() {
        let (dir, _db_path, db) = seeded_journal("verified");
        let store = FsSnapshotStore::new(dir.path().join("backups"));

        let size = store.write(&db, "backup-2026-08-04-12h00m00.db").unwrap();
        assert!(size > 0);

        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].file_name, "backup-2026-08-04-12h00m00.db");

        // The written file really is an openable journal carrying the same entries.
        let path = store.read("backup-2026-08-04-12h00m00.db").unwrap();
        let described = describe_snapshot(&path);
        assert_eq!(described.entry_count, Some(2));
        assert_eq!(
            described.entry_date_range,
            Some(("2024-01-15".to_string(), "2024-03-20".to_string()))
        );
        assert_eq!(described.auth_slot_types, vec!["password".to_string()]);
    }

    #[test]
    fn test_snapshot_write_is_atomic_on_failure() {
        let (dir, _db_path, db) = seeded_journal("atomic");
        let backups = dir.path().join("backups");
        let store = FsSnapshotStore::new(&backups);

        // Fault injection: occupy the final name with a directory, so the rename cannot
        // succeed after `VACUUM INTO` has already written a complete temp file.
        fs::create_dir_all(backups.join("backup-2026-08-04-12h00m00.db")).unwrap();

        let result = store.write(&db, "backup-2026-08-04-12h00m00.db");
        assert!(result.is_err(), "the write should have failed");

        // No `.tmp` survives, and nothing that `list` would report as a snapshot.
        let leftovers: Vec<_> = fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .collect();
        assert!(
            leftovers.is_empty(),
            "an interrupted write left files behind: {:?}",
            leftovers.iter().map(|e| e.file_name()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_verification_rejects_a_snapshot_the_master_key_cannot_decrypt() {
        let (dir, _db_path, db) = seeded_journal("wrong-key");
        let store = FsSnapshotStore::new(dir.path().join("backups"));
        store.write(&db, "backup-2026-08-04-12h00m00.db").unwrap();
        let path = store.read("backup-2026-08-04-12h00m00.db").unwrap();

        let foreign_key = cipher::Key::from_slice(&[9u8; 32]).unwrap();
        let result = verify_snapshot(&path, &foreign_key);

        assert!(
            result.is_err(),
            "verification passed with a key that cannot decrypt the snapshot"
        );
    }

    #[test]
    fn test_verification_accepts_a_journal_with_no_encrypted_content() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        let db = create_database(&db_path, "test_password".to_string()).unwrap();
        let store = FsSnapshotStore::new(dir.path().join("backups"));

        // A brand-new journal has auth slots but no entries and no tags.
        store.write(&db, "backup-2026-08-04-12h00m00.db").unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
    }

    // ── Task F1: full-content verification ────────────────────────────────────────────

    /// A 1×1 white PNG, base64-encoded. Small enough to embed inline; large enough to be a
    /// real, decodable image so thumbnail generation actually runs.
    const TINY_PNG_B64: &str =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    #[test]
    fn test_verification_rejects_corruption_in_a_non_first_encrypted_entry_field() {
        let (dir, _db_path, db) = seeded_journal("corrupt-non-first-field");
        let store = FsSnapshotStore::new(dir.path().join("backups"));
        store.write(&db, "backup-2026-08-04-12h00m00.db").unwrap();
        let path = store.read("backup-2026-08-04-12h00m00.db").unwrap();

        // Corrupt the *second* entry's text only. The old single-sample verifier checked
        // only the first entry's title, which stays perfectly decryptable here.
        let conn = rusqlite::Connection::open(&path).unwrap();
        let updated = conn
            .execute(
                "UPDATE entries SET text_encrypted = x'ffffffffffffffff' WHERE date = '2024-03-20'",
                [],
            )
            .unwrap();
        assert_eq!(updated, 1);
        drop(conn);

        let result = verify_snapshot(&path, db.key());
        assert!(
            result.is_err(),
            "verification passed even though a non-first entry's text is corrupt"
        );
    }

    #[test]
    fn test_verification_checks_every_encrypted_column() {
        use crate::db::{add_tag_to_entry, create_tag, insert_entry_with_images, EntryMetadata};

        let dir = tempfile::Builder::new()
            .prefix("mini-diarium-store-full-verify-")
            .tempdir()
            .unwrap();
        let db_path = dir.path().join("diary.db");
        let db = create_database(&db_path, "test_password".to_string()).unwrap();

        let entry = DiaryEntry {
            id: 0,
            date: "2024-05-01".to_string(),
            title: "With image".to_string(),
            text: format!(r#"<p>Photo</p><img src="data:image/png;base64,{TINY_PNG_B64}">"#),
            word_count: 1,
            date_created: "2024-05-01T00:00:00Z".to_string(),
            date_updated: "2024-05-01T00:00:00Z".to_string(),
            metadata: Some(EntryMetadata {
                font_family: Some("Serif".to_string()),
                font_size: Some(16.0),
            }),
            locked: false,
        };
        let entry_id = insert_entry_with_images(&db, &entry).unwrap();
        let tag = create_tag(&db, "personal").unwrap();
        add_tag_to_entry(&db, entry_id, tag.id).unwrap();
        crate::db::add_attachment_to_entry(&db, entry_id, "notes.txt", b"attached").unwrap();

        crate::db::set_daily_headings(&db, &["Health".to_string()]).unwrap();
        // No production code writes the template name yet, so fill the column directly.
        db.conn()
            .execute(
                "UPDATE entry_templates SET name_encrypted = ?1",
                [cipher::encrypt(db.key(), b"name").unwrap()],
            )
            .unwrap();

        let store = FsSnapshotStore::new(dir.path().join("backups"));
        // The write itself already runs full verification — if it fails here, one of the
        // new fields is wrongly rejected on genuinely valid content.
        store.write(&db, "backup-2026-08-04-12h00m00.db").unwrap();
        let path = store.read("backup-2026-08-04-12h00m00.db").unwrap();

        let columns: [(&str, &str, &str); 9] = [
            ("entries", "entry_metadata_encrypted", "date = '2024-05-01'"),
            ("entries", "preview_enc", "date = '2024-05-01'"),
            ("tags", "name_encrypted", "1 = 1"),
            ("images", "data", "1 = 1"),
            ("images", "thumbnail_data", "1 = 1"),
            ("attachments", "data", "1 = 1"),
            ("entry_attachments", "name_encrypted", "1 = 1"),
            ("entry_templates", "name_encrypted", "1 = 1"),
            ("entry_templates", "body_encrypted", "1 = 1"),
        ];

        for (table, column, predicate) in columns {
            // A fresh scratch copy per column so each corruption is tested against an
            // otherwise-intact snapshot, not one already broken by a previous iteration.
            let scratch = dir.path().join(format!("scratch-{table}-{column}.db"));
            fs::copy(&path, &scratch).unwrap();

            let conn = rusqlite::Connection::open(&scratch).unwrap();
            let updated = conn
                .execute(
                    &format!("UPDATE {table} SET {column} = x'ffffffffffffffff' WHERE {predicate}"),
                    [],
                )
                .unwrap();
            assert!(
                updated >= 1,
                "no {table}.{column} row was available to corrupt"
            );
            drop(conn);

            let result = verify_snapshot(&scratch, db.key());
            assert!(
                result.is_err(),
                "verification passed with a corrupt {table}.{column}"
            );
        }
    }

    #[test]
    fn test_verification_rejects_a_missing_required_entries_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("no-entries.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version (version INTEGER NOT NULL);
             INSERT INTO schema_version (version) VALUES (13);
             CREATE TABLE auth_slots (
                 id INTEGER PRIMARY KEY,
                 type TEXT NOT NULL,
                 public_key BLOB,
                 wrapped_key BLOB NOT NULL
             );
             INSERT INTO auth_slots (type, wrapped_key) VALUES ('password', x'00');",
        )
        .unwrap();
        drop(conn);

        let key = cipher::Key::from_slice(&[1u8; 32]).unwrap();
        let err = verify_snapshot(&path, &key)
            .expect_err("verification passed on a snapshot with no entries table at all");
        assert!(
            err.contains("entries table"),
            "a missing required table must fail structurally, not be treated as an empty \
             journal: got {err:?}"
        );
    }

    #[test]
    fn test_temp_files_are_never_listed_as_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(
            backups.join("snapshot-backup-2026-08-04-12h00m00.db.tmp"),
            "x",
        )
        .unwrap();
        fs::write(backups.join("backup-2026-08-04-12h00m00.db"), "x").unwrap();
        fs::write(backups.join("readme.txt"), "x").unwrap();

        let store = FsSnapshotStore::new(&backups);
        let listed = store.list().unwrap();

        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].file_name, "backup-2026-08-04-12h00m00.db");

        assert_eq!(store.sweep_temp_files().unwrap(), 1);
        assert!(!backups
            .join("snapshot-backup-2026-08-04-12h00m00.db.tmp")
            .exists());
        assert!(
            backups.join("readme.txt").exists(),
            "sweep must not touch unrelated files"
        );
    }

    #[test]
    fn test_list_distinguishes_a_missing_directory_from_an_unusable_one() {
        // Collapsing both into "no snapshots" is how a blocked backups path came to read as
        // healthy: the listing looked like a first run, so nothing else had reason to object.
        let dir = tempfile::tempdir().unwrap();

        let missing = FsSnapshotStore::new(dir.path().join("never-created"));
        assert!(
            missing.list().unwrap().is_empty(),
            "a backups directory that does not exist yet is a first run, not a fault"
        );
        assert_eq!(dir_state(missing.dir()), DirState::Absent);

        let occupied = dir.path().join("occupied");
        fs::write(&occupied, "not a directory").unwrap();
        let blocked = FsSnapshotStore::new(&occupied);
        assert!(
            blocked.list().is_err(),
            "a backups path that cannot be enumerated must surface as an error"
        );
        assert_eq!(dir_state(&occupied), DirState::Blocked);
        assert_eq!(
            dir_state(&occupied.join("diary")),
            DirState::Blocked,
            "a file occupying a parent blocks the nested path the app actually uses"
        );

        assert_eq!(dir_state(dir.path()), DirState::Usable);
    }

    #[test]
    fn test_every_name_taking_method_refuses_to_escape_the_backups_directory() {
        // Snapshot names arrive from the frontend once the `backup` command group exists,
        // so `dir.join(name)` is joining untrusted input. The prefix/suffix affixes alone do
        // not contain it: `backup-../../diary.db` satisfies both.
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        let outside = dir.path().join("diary.db");
        fs::write(&outside, "the live journal").unwrap();
        fs::write(backups.join(MANIFEST_FILE_FOR_TEST), "{}").unwrap();

        let store = FsSnapshotStore::new(&backups);

        for hostile in [
            "backup-../diary.db",
            "backup-..\\diary.db",
            "../diary.db",
            "..\\diary.db",
            "/etc/passwd",
            MANIFEST_FILE_FOR_TEST,
        ] {
            assert!(store.read(hostile).is_err(), "read accepted {hostile:?}");
            assert!(
                store.delete(hostile).is_err(),
                "delete accepted {hostile:?}"
            );
            assert!(store.stat(hostile).is_err(), "stat accepted {hostile:?}");
        }

        assert!(outside.exists(), "a hostile name reached outside the store");
        assert!(
            backups.join(MANIFEST_FILE_FOR_TEST).exists(),
            "the manifest is not a snapshot and must not be deletable as one"
        );
    }

    /// Local copy so this test does not reach into the `manifest` module for one constant.
    const MANIFEST_FILE_FOR_TEST: &str = "manifest.json";

    // ── Naming ───────────────────────────────────────────────────────────────────────

    #[test]
    fn test_two_snapshots_in_the_same_minute_are_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let at = Local
            .from_local_datetime(
                &NaiveDateTime::parse_from_str("2026-08-04-12h00m00", NAME_FORMAT).unwrap(),
            )
            .earliest()
            .unwrap();
        let later = at + chrono::Duration::seconds(30);

        let first = snapshot_file_name(dir.path(), at);
        fs::write(dir.path().join(&first), "x").unwrap();
        let second = snapshot_file_name(dir.path(), later);

        assert_ne!(
            first, second,
            "minute-resolution names collapsed two snapshots in the same minute"
        );
        assert!(first < second, "names must sort chronologically");
    }

    #[test]
    fn test_same_second_collision_gets_a_distinct_name() {
        let dir = tempfile::tempdir().unwrap();
        let at = Local
            .from_local_datetime(
                &NaiveDateTime::parse_from_str("2026-08-04-12h00m00", NAME_FORMAT).unwrap(),
            )
            .earliest()
            .unwrap();

        let first = snapshot_file_name(dir.path(), at);
        fs::write(dir.path().join(&first), "x").unwrap();
        let second = snapshot_file_name(dir.path(), at);

        assert_ne!(first, second);
        assert!(is_snapshot_file_name(&second));
        assert!(parse_snapshot_timestamp(&second).is_some());
    }

    #[test]
    fn test_parses_both_legacy_and_current_file_names() {
        // Legacy, minute resolution — written by every version before this engine.
        let legacy = parse_snapshot_timestamp("backup-2024-01-15-12h00.db").unwrap();
        // Current, second resolution.
        let current = parse_snapshot_timestamp("backup-2024-01-15-12h00m30.db").unwrap();
        // Collision-suffixed.
        let suffixed = parse_snapshot_timestamp("backup-2024-01-15-12h00m30-1.db").unwrap();

        assert!(legacy < current);
        assert_eq!(current, suffixed);
        assert_eq!(parse_snapshot_timestamp("readme.txt"), None);
        assert_eq!(parse_snapshot_timestamp("backup-not-a-date.db"), None);
    }

    #[test]
    fn test_change_counter_of_a_missing_file_is_unknown() {
        assert_eq!(
            read_change_counter(Path::new("definitely-not-a-file.db")),
            None
        );
    }

    // ── Task 4.2: the restore primitives ─────────────────────────────────────────────

    #[test]
    fn test_stage_and_finalize_restore_swaps_the_journal() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        fs::write(&db_path, b"old content").unwrap();
        let source = dir.path().join("backup-2026-08-04-12h00m00.db");
        fs::write(&source, b"new content").unwrap();

        let staged = stage_restore_copy(&db_path, &source).unwrap();
        assert_eq!(fs::read(&staged).unwrap(), b"new content");
        // Staging must not touch the live file yet.
        assert_eq!(fs::read(&db_path).unwrap(), b"old content");

        finalize_restore(&db_path, &staged).unwrap();

        assert_eq!(fs::read(&db_path).unwrap(), b"new content");
        assert!(
            !staged.exists(),
            "the staged temp file must not survive a successful restore"
        );
    }

    #[test]
    fn test_stage_restore_copy_overwrites_a_leftover_temp_file() {
        // A previous restore attempt that never reached finalize would otherwise poison
        // every subsequent one.
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        fs::write(&db_path, b"live").unwrap();
        fs::write(dir.path().join("diary.db.restoring.tmp"), b"stale leftover").unwrap();

        let source = dir.path().join("backup-2026-08-04-12h00m00.db");
        fs::write(&source, b"fresh copy").unwrap();

        let staged = stage_restore_copy(&db_path, &source).unwrap();
        assert_eq!(fs::read(&staged).unwrap(), b"fresh copy");
    }

    #[test]
    fn test_finalize_restore_leaves_no_temp_file_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        // A directory occupying the target name makes the rename fail.
        let db_path = dir.path().join("diary.db");
        fs::create_dir_all(&db_path).unwrap();
        let staged = dir.path().join("diary.db.restoring.tmp");
        fs::write(&staged, b"content").unwrap();

        assert!(finalize_restore(&db_path, &staged).is_err());
        assert!(
            !staged.exists(),
            "a failed finalize left the temp file behind"
        );
    }

    // ── Task 5.3: local-only journals keep key-less backups ──────────────────────────

    #[test]
    fn test_backups_directory_never_contains_key_material() {
        // Plan Assumption 2 / finding B-9: a local-only (passwordless) journal's `auto_key`
        // lives only in `config.json`, on this device, and must never be written into the
        // backups directory. The wrapped *master* key legitimately appears in every snapshot's
        // `auth_slots` table — that ciphertext is not the secret this test guards. Scanning for
        // the raw `auto_key` bytes specifically is what keeps this test from being satisfied by
        // encryption alone.
        use crate::backup::{create_snapshot, BackupContext, SnapshotTrigger};
        use crate::db::{create_database_auto, insert_entry, DiaryEntry};

        let dir = tempfile::Builder::new()
            .prefix("mini-diarium-store-no-key-leak-")
            .tempdir()
            .unwrap();
        let db_path = dir.path().join("diary.db");
        let backups_dir = dir.path().join("backups");
        let auto_key: [u8; 32] = [
            0x4b, 0x9a, 0x1c, 0x7d, 0xe2, 0x33, 0x88, 0x0f, 0x56, 0xa7, 0xd1, 0x64, 0xf2, 0x3e,
            0x91, 0x0c, 0x5d, 0xb8, 0x27, 0x4a, 0x9e, 0x61, 0x3b, 0xc0, 0xf7, 0x1a, 0x85, 0x2d,
            0x69, 0xe4, 0x0b, 0x93,
        ];

        let db = create_database_auto(&db_path, &auto_key).unwrap();
        insert_entry(
            &db,
            &DiaryEntry {
                id: 0,
                date: "2024-06-01".to_string(),
                title: "Local only entry".to_string(),
                text: "body".to_string(),
                word_count: 1,
                date_created: "2024-06-01T00:00:00Z".to_string(),
                date_updated: "2024-06-01T00:00:00Z".to_string(),
                metadata: None,
                locked: false,
            },
        )
        .unwrap();

        create_snapshot(
            &db,
            &BackupContext::fixture(&db_path, &backups_dir, Some("0.6.4")),
            SnapshotTrigger::Manual,
        )
        .unwrap();

        // A second snapshot, so the change-counter dedup path and retention both run at least
        // once against real state before the scan.
        insert_entry(
            &db,
            &DiaryEntry {
                id: 0,
                date: "2024-06-02".to_string(),
                title: "Second".to_string(),
                text: "body".to_string(),
                word_count: 1,
                date_created: "2024-06-02T00:00:00Z".to_string(),
                date_updated: "2024-06-02T00:00:00Z".to_string(),
                metadata: None,
                locked: false,
            },
        )
        .unwrap();
        create_snapshot(
            &db,
            &BackupContext::fixture(&db_path, &backups_dir, Some("0.6.4")),
            SnapshotTrigger::Manual,
        )
        .unwrap();

        assert!(
            backups_dir.exists(),
            "the scan below would silently pass over nothing if snapshots were never written"
        );

        let mut scanned_files = 0;
        for entry in fs::read_dir(&backups_dir).unwrap() {
            let path = entry.unwrap().path();
            if !path.is_file() {
                continue;
            }
            scanned_files += 1;
            let bytes = fs::read(&path).unwrap();
            assert!(
                !contains_subslice(&bytes, &auto_key),
                "the raw auto_key bytes were found in {}",
                path.display()
            );
        }
        assert!(
            scanned_files >= 3,
            "expected manifest.json plus at least two backup-*.db files, found {scanned_files}"
        );
    }

    fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
        if needle.is_empty() || haystack.len() < needle.len() {
            return false;
        }
        haystack.windows(needle.len()).any(|w| w == needle)
    }
}
