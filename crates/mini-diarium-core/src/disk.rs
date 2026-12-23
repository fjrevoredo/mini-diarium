//! Keeps free disk space for the system while an import or export writes.
//!
//! An endless plugin script or a very large file would otherwise fill the disk, and then the
//! journal itself and other programs cannot write.

use std::path::{Path, PathBuf};

pub const ERR_DISK_SPACE: &str = "There is not enough free disk space";

const RESERVE_BYTES: u64 = 200 * 1024 * 1024;
/// The free space is read again after this many written bytes.
const STEP_BYTES: u64 = 8 * 1024 * 1024;

type ReadFreeSpace = Box<dyn FnMut(&Path) -> Option<u64> + Send>;

pub struct DiskGuard {
    dir: PathBuf,
    read: ReadFreeSpace,
    since_last_read: Option<u64>,
}

impl DiskGuard {
    /// Watches the volume that holds `file`.
    pub fn for_file(file: &Path) -> Self {
        Self::with_source(file, Box::new(free_space))
    }

    pub(crate) fn with_source(file: &Path, read: ReadFreeSpace) -> Self {
        Self {
            dir: file.parent().unwrap_or(file).to_owned(),
            read,
            since_last_read: None,
        }
    }

    /// Call before a write of `bytes`. An unknown free space does not block: the write itself
    /// then reports a full disk.
    pub fn before_write(&mut self, bytes: usize) -> Result<(), String> {
        let bytes = bytes as u64;
        if let Some(written) = &mut self.since_last_read {
            *written += bytes;
            if *written < STEP_BYTES {
                return Ok(());
            }
        }
        self.since_last_read = Some(0);
        match (self.read)(&self.dir) {
            Some(free) if free < RESERVE_BYTES.saturating_add(bytes) => {
                Err(ERR_DISK_SPACE.to_string())
            }
            _ => Ok(()),
        }
    }
}

/// The space that this user can still use, with quotas applied.
#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    // The empty component adds the final backslash that a network share needs.
    let dir: Vec<u16> = dir.join("").as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `dir` ends with a zero and lives longer than the call. `free` is a valid target,
    // and the two values that are not needed may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            dir.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

/// The space that this user can still use.
#[cfg(unix)]
fn free_space(dir: &Path) -> Option<u64> {
    let stat = rustix::fs::statvfs(dir).ok()?;
    stat.f_bavail.checked_mul(stat.f_frsize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_source_knows_the_temporary_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_space(dir.path()).unwrap() > 0);
        assert_eq!(free_space(&dir.path().join("missing")), None);
    }

    #[test]
    fn a_write_must_leave_the_reserve() {
        let check = |free, bytes| {
            DiskGuard::with_source(Path::new("dir/file"), Box::new(move |_| free))
                .before_write(bytes)
        };
        assert_eq!(check(Some(RESERVE_BYTES + 10), 10), Ok(()));
        assert_eq!(
            check(Some(RESERVE_BYTES + 10), 11).unwrap_err(),
            ERR_DISK_SPACE
        );
        assert_eq!(check(None, usize::MAX), Ok(()));
    }

    #[test]
    fn the_space_is_read_again_after_each_step() {
        let mut free = RESERVE_BYTES * 2;
        let mut guard = DiskGuard::with_source(
            Path::new("dir/file"),
            Box::new(move |dir| {
                assert_eq!(dir, Path::new("dir"));
                free -= RESERVE_BYTES;
                Some(free + 1)
            }),
        );
        guard.before_write(1).unwrap();
        guard.before_write(STEP_BYTES as usize - 1).unwrap();
        assert_eq!(guard.before_write(1).unwrap_err(), ERR_DISK_SPACE);
    }
}
