//! File primitives for a store that can be slow, shared or gone.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::super::is_snapshot_file_name;

const BLOCK: usize = 1024 * 1024;
/// A copy flushes after this many bytes. The system cache takes writes much faster than a slow
/// drive, and one flush of a large file would then look like a drive that does not answer.
const FLUSH_BYTES: usize = 8 * BLOCK;
const TEMP_PREFIX: &str = ".fenmark-";
const TEMP_SUFFIX: &str = ".tmp";

/// A point in an operation where the store can block or fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Check,
    Copy,
    Flush,
    Compare,
    Rename,
    Manifest,
    Delete,
}

/// The seam between the engine and the clock of the caller.
///
/// `before` runs ahead of every operation on the store and between the blocks of a copy. The
/// app uses it to see progress and to cancel; tests use it to hold or fail one exact step.
/// An error stops the operation as an I/O error at that step does.
pub trait StoreIo: Send + Sync {
    fn before(&self, step: Step) -> io::Result<()>;

    /// Whether a late operation may still change the catalog, the outbox or the store. Asked
    /// again under the catalog lock.
    fn cancelled(&self) -> bool {
        false
    }
}

/// The plain implementation: no hook, never cancelled.
pub struct RealIo;

impl StoreIo for RealIo {
    fn before(&self, _: Step) -> io::Result<()> {
        Ok(())
    }
}

/// The result of an operation on the store. A fixed category and never a message, because an
/// operating system message can contain the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyStatus {
    Published,
    /// The folder or the store is not there, or does not answer.
    Unavailable,
    /// The folder is there, but its manifest is missing, damaged or from another journal.
    NotOurStore,
    Full,
    Denied,
    /// The copy did not match its source.
    Corrupt,
    Cancelled,
}

impl CopyStatus {
    /// Text for the user, without a path. It must not start with "Failed to": the frontend
    /// maps that prefix to a general file permission message.
    pub fn message(self) -> &'static str {
        match self {
            Self::Published => "The backup was copied to the backup folder",
            Self::Unavailable => "The backup folder is not available",
            Self::NotOurStore => "The backup folder does not hold the backups of this journal",
            Self::Full => "Backup disk full",
            Self::Denied => "The backup folder does not allow this change",
            Self::Corrupt => "The copy of the backup is damaged",
            Self::Cancelled => "The backup folder operation was cancelled",
        }
    }
}

impl From<CopyStatus> for String {
    fn from(status: CopyStatus) -> Self {
        status.message().into()
    }
}

impl From<io::Error> for CopyStatus {
    fn from(e: io::Error) -> Self {
        #[cfg(windows)]
        let full = matches!(e.raw_os_error(), Some(39 | 112 | 1295));
        #[cfg(target_os = "linux")]
        let full = matches!(e.raw_os_error(), Some(28 | 122));
        #[cfg(not(any(windows, target_os = "linux")))]
        let full = matches!(e.raw_os_error(), Some(28 | 69));
        if full {
            return Self::Full;
        }
        match e.kind() {
            io::ErrorKind::PermissionDenied => Self::Denied,
            io::ErrorKind::Interrupted => Self::Cancelled,
            io::ErrorKind::InvalidData => Self::Corrupt,
            _ => Self::Unavailable,
        }
    }
}

/// The error for a cancelled operation. `CopyStatus` maps it to `Cancelled`.
pub fn cancelled_error() -> io::Error {
    io::Error::from(io::ErrorKind::Interrupted)
}

pub(crate) fn step(io: &dyn StoreIo, step: Step) -> io::Result<()> {
    if io.cancelled() {
        return Err(cancelled_error());
    }
    io.before(step)?;
    if io.cancelled() {
        return Err(cancelled_error());
    }
    Ok(())
}

/// Whether `path` is a real directory.
///
/// `is_symlink` is also true for a Windows junction and every other name-surrogate reparse
/// point, and false for the placeholder tags of cloud software, which must stay usable.
pub(crate) fn is_plain_dir(path: &Path) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    Ok(meta.is_dir() && !meta.file_type().is_symlink())
}

/// Whether `path` is a real file. See [`is_plain_dir`] for the reparse points.
pub(crate) fn is_plain_file(path: &Path) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    Ok(meta.is_file() && !meta.file_type().is_symlink())
}

/// Whether `name` is a snapshot name this engine can have written in an external store.
/// Stricter than [`is_snapshot_file_name`], because the names here come from a shared folder.
pub(crate) fn is_owned_snapshot(name: &str) -> bool {
    is_snapshot_file_name(name)
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
}

pub(crate) fn random_hex() -> String {
    hex::encode(rand::random::<[u8; 8]>())
}

pub(crate) fn temp_name() -> String {
    format!("{TEMP_PREFIX}{}{TEMP_SUFFIX}", random_hex())
}

pub(crate) fn is_owned_temp(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX)
        .and_then(|n| n.strip_suffix(TEMP_SUFFIX))
        .is_some_and(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Deletes a file this operation created if the operation does not complete.
pub(crate) struct TempGuard(Option<PathBuf>);

impl TempGuard {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }
    pub(crate) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// Size and SHA-256 of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    pub size: u64,
    pub sha256: String,
}

/// Reads `from` in blocks, gives each block to `sink` and returns the fingerprint of the bytes.
fn pump(
    from: &mut File,
    io: &dyn StoreIo,
    at: Step,
    mut sink: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Fingerprint> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; BLOCK];
    let mut size = 0;
    loop {
        step(io, at)?;
        let n = match from.read(&mut buffer) {
            Ok(n) => n,
            // A signal, not a cancelled operation.
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        sink(&buffer[..n])?;
        size += n as u64;
    }
    Ok(Fingerprint {
        size,
        sha256: hex::encode(hash.finalize()),
    })
}

pub(crate) fn fingerprint(path: &Path, io: &dyn StoreIo) -> io::Result<Fingerprint> {
    pump(&mut File::open(path)?, io, Step::Compare, |_| Ok(()))
}

/// Copies `from` to the new file `to`, flushes it, reads it back and compares.
///
/// `to` must not exist. On an error the partial file is removed, as far as the store allows.
pub(crate) fn copy_verified(from: &Path, to: &Path, io: &dyn StoreIo) -> io::Result<Fingerprint> {
    let mut source = File::open(from)?;
    step(io, Step::Copy)?;
    let mut target = OpenOptions::new().write(true).create_new(true).open(to)?;
    let guard = TempGuard::new(to.to_owned());
    let result = (|| {
        let mut unflushed = 0;
        let written = pump(&mut source, io, Step::Copy, |block| {
            target.write_all(block)?;
            unflushed += block.len();
            if unflushed >= FLUSH_BYTES {
                step(io, Step::Flush)?;
                flush(&target)?;
                unflushed = 0;
            }
            Ok(())
        })?;
        step(io, Step::Flush)?;
        flush(&target)?;
        Ok::<_, io::Error>(written)
    })();
    // Windows cannot delete a file with an open handle.
    drop(target);
    let written = result?;
    if fingerprint(to, io)? != written {
        return Err(io::ErrorKind::InvalidData.into());
    }
    guard.keep();
    Ok(written)
}

/// Flushes a file. Some FUSE file systems have no flush; the read-back compare still runs.
pub(crate) fn flush(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
            ) =>
        {
            Ok(())
        }
        other => other,
    }
}

/// Renames `from` to `to` in the same folder and fails with `AlreadyExists` when `to` exists.
pub(crate) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        // The resolved parent has the `\\?\` form, which has no 260 character limit.
        let parent = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let parent = parent.canonicalize()?;
        let name = |p: &Path| p.file_name().map(|n| parent.join(n));
        let from = name(from).ok_or(io::ErrorKind::InvalidInput)?;
        let to = name(to).ok_or(io::ErrorKind::InvalidInput)?;
        crate::config::win_atomic::move_file_write_through(&from, &to)
    }
    #[cfg(not(windows))]
    {
        match fs::hard_link(from, to) {
            Ok(()) => {
                // Both names are the same file now, so a leftover temporary name is harmless.
                let _ = fs::remove_file(from);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            Err(_) => reserve_and_rename(from, to)?,
        }
        if let Some(parent) = to.parent() {
            super::super::store::fsync_dir(parent);
        }
        Ok(())
    }
}

/// For file systems without hard links (exFAT, many SMB mounts): `create_new` reserves the
/// name, and the rename then replaces only that empty reservation.
#[cfg(not(windows))]
pub(super) fn reserve_and_rename(from: &Path, to: &Path) -> io::Result<()> {
    drop(OpenOptions::new().write(true).create_new(true).open(to)?);
    let renamed = fs::rename(from, to);
    if renamed.is_err() {
        let _ = fs::remove_file(to);
    }
    renamed
}

/// Writes `bytes` to `dir/name` through a random temporary name. Replaces an old version.
pub(crate) fn write_replace(
    dir: &Path,
    name: &str,
    bytes: &[u8],
    io: &dyn StoreIo,
) -> io::Result<()> {
    let temp = dir.join(temp_name());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let guard = TempGuard::new(temp.clone());
    let written = file.write_all(bytes).and_then(|()| flush(&file));
    drop(file);
    written?;
    if io.cancelled() {
        return Err(cancelled_error());
    }
    fs::rename(&temp, dir.join(name))?;
    guard.keep();
    super::super::store::fsync_dir(dir);
    Ok(())
}
