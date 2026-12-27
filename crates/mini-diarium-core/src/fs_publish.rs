//! Private staging and no-replace atomic file publication shared by journal creation and move.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

const MAX_STAGING_ATTEMPTS: usize = 16;

/// Outcome error when publishing a staged file without replacing an existing destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    /// A file or directory already exists at the destination path. The existing entry was not touched.
    AlreadyExists,
    /// The underlying filesystem does not support atomic no-replace publication.
    Unsupported(String),
    /// Another I/O error occurred.
    Io(String),
}

impl std::fmt::Display for PublishError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PublishError::AlreadyExists => write!(f, "Destination file already exists"),
            PublishError::Unsupported(msg) => {
                write!(f, "Filesystem does not support safe publication: {msg}")
            }
            PublishError::Io(msg) => write!(f, "{msg}"),
        }
    }
}

/// Creates a brand-new, private staging file in the same directory as `dest`.
///
/// The filename is randomized so it cannot collide with or truncate any pre-existing file.
/// On Unix it is created with mode `0o600`; on Windows it gets a current-user-only DACL.
pub fn create_private_staging_file(dest: &Path, tag: &str) -> Result<(PathBuf, File), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| "Destination path has no parent directory".to_string())?;
    let base = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("diary.db");
    // Keep the staged filename well below the 255-byte component limit even when `base`
    // is near the 200-byte registration cap.
    let prefix: String = base.chars().take(32).collect();

    for _ in 0..MAX_STAGING_ATTEMPTS {
        let suffix = hex::encode(rand::random::<[u8; 8]>());
        let name = format!(".{prefix}.{tag}.{suffix}.tmp");
        let staged = parent.join(name);
        match open_private_new(&staged) {
            Ok(file) => return Ok((staged, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create staging file: {e}")),
        }
    }
    Err("Failed to allocate unique staging file".to_string())
}

fn open_private_new(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }
    #[cfg(windows)]
    {
        crate::config::win_atomic::create_private_temp_file(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    }
}

/// Best-effort parent directory fsync on Unix after publication.
pub fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    {
        if let Some(parent) = path.parent() {
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Publishes `staged` to `dest` without replacing any pre-existing entry at `dest`.
///
/// - On Windows, uses `MoveFileExW(..., MOVEFILE_WRITE_THROUGH)` without
///   `MOVEFILE_REPLACE_EXISTING`, which atomically fails with `AlreadyExists` if `dest` exists.
/// - On Unix, uses atomic `hard_link(staged, dest)` followed by removing `staged`. Unlike
///   `rename(2)`, `link(2)` never clobbers an existing destination. If the filesystem does
///   not support hard links, returns [`PublishError::Unsupported`] rather than falling back
///   to a clobbering rename.
pub fn publish_file_no_replace(staged: &Path, dest: &Path) -> Result<(), PublishError> {
    #[cfg(windows)]
    {
        match crate::config::win_atomic::move_file_write_through(staged, dest) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(PublishError::AlreadyExists),
            // ERROR_FILE_EXISTS (80) or ERROR_ALREADY_EXISTS (183)
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => {
                Err(PublishError::AlreadyExists)
            }
            Err(e) => Err(PublishError::Io(format!("Failed to publish file: {e}"))),
        }
    }
    #[cfg(unix)]
    {
        match std::fs::hard_link(staged, dest) {
            Ok(()) => {
                let _ = std::fs::remove_file(staged);
                sync_parent_dir(dest);
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(PublishError::AlreadyExists),
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                Err(PublishError::Unsupported(e.to_string()))
            }
            // EOPNOTSUPP / ENOTSUP / EPERM / EXDEV on filesystems that disallow hard links
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(95 | 45 | 1 | 18) // Linux EOPNOTSUPP=95, macOS ENOTSUP=45, EPERM=1, EXDEV=18
                ) =>
            {
                Err(PublishError::Unsupported(e.to_string()))
            }
            Err(e) => Err(PublishError::Io(format!("Failed to publish file: {e}"))),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (staged, dest);
        Err(PublishError::Unsupported(
            "Unsupported platform for no-replace publication".to_string(),
        ))
    }
}

/// Streams `path` and returns its lowercase hex SHA-256 digest.
pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut file = File::open(path).map_err(|e| format!("Failed to read file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed to read file: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Platform-specific stable identity of an existing filesystem entry (survives renames and
/// identifies hard links / aliases pointing to the same underlying file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    #[cfg(windows)]
    volume_serial: u32,
    #[cfg(windows)]
    file_index: u64,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

/// Returns the stable OS file identity of `path` (following symlinks to the target file).
pub fn file_identity(path: &Path) -> io::Result<FileIdentity> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        };

        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is NUL-terminated UTF-16. Opening with access `0` (metadata-only)
        // and all share flags succeeds even when another handle has the file open, without
        // requesting read/write data access.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `handle` is valid and `info` is properly initialized for output.
        let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
        let err = if ok == 0 {
            Some(io::Error::last_os_error())
        } else {
            None
        };
        // SAFETY: `handle` is owned solely by this function and closed once.
        unsafe {
            CloseHandle(handle);
        }
        if let Some(e) = err {
            return Err(e);
        }
        let file_index = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
        Ok(FileIdentity {
            volume_serial: info.dwVolumeSerialNumber,
            file_index,
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(path)?;
        Ok(FileIdentity {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "File identity unavailable on this platform",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn file_identity_matches_hard_links_and_distinguishes_replacements() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.db");
        let b = tmp.path().join("b.db");
        let link = tmp.path().join("a_hardlink.pdf");
        std::fs::write(&a, b"alpha").unwrap();
        std::fs::write(&b, b"bravo").unwrap();
        std::fs::hard_link(&a, &link).unwrap();

        let id_a = file_identity(&a).unwrap();
        let id_b = file_identity(&b).unwrap();
        let id_link = file_identity(&link).unwrap();
        assert_eq!(id_a, id_link, "hard link must share file identity");
        assert_ne!(id_a, id_b, "distinct files must have distinct identities");
    }

    #[test]
    fn publish_file_no_replace_moves_staged_and_preserves_existing_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("diary.db");

        // 1. Fresh destination succeeds.
        let (staged, mut file) = create_private_staging_file(&dest, "test").unwrap();
        file.write_all(b"new-journal").unwrap();
        file.sync_all().unwrap();
        drop(file);

        publish_file_no_replace(&staged, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new-journal");
        assert!(!staged.exists());

        // 2. Existing destination is NEVER overwritten.
        let (staged2, mut file2) = create_private_staging_file(&dest, "test").unwrap();
        file2.write_all(b"competing-overwrite").unwrap();
        file2.sync_all().unwrap();
        drop(file2);

        let err = publish_file_no_replace(&staged2, &dest).unwrap_err();
        assert_eq!(err, PublishError::AlreadyExists);
        assert_eq!(std::fs::read(&dest).unwrap(), b"new-journal");
        assert!(staged2.exists());
        std::fs::remove_file(&staged2).unwrap();
    }
}
