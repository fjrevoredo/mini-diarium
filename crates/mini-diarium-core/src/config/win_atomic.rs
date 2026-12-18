//! Windows-specific private temp-file creation and ACL-preserving atomic replacement
//! for `config.json` (TODO-0182).

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, LocalFree, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, MoveFileExW, ReplaceFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL,
    MOVEFILE_WRITE_THROUGH,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a valid Win32 handle owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct LocalAllocGuard(*mut core::ffi::c_void);

impl Drop for LocalAllocGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by a Win32 API that documents `LocalFree` cleanup.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

/// Returns the current process user's SID as a string (e.g. `S-1-5-21-...`).
pub(super) fn current_user_sid_string() -> io::Result<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle valid for the current process;
    // `OpenProcessToken` writes a real token handle into `token` on success.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle(token);

    let mut needed: u32 = 0;
    // SAFETY: Querying required buffer size with a null buffer and zero length is the
    // documented `GetTokenInformation` pattern; `needed` receives the byte count.
    unsafe {
        GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }

    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` has length `needed` bytes and is valid for writes; `TokenUser` writes
    // a `TOKEN_USER` struct followed by the SID bytes into `buf`.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `GetTokenInformation(TokenUser)` succeeded, so the prefix of `buf` holds a valid
    // `TOKEN_USER` whose `User.Sid` points into `buf`. Using `read_unaligned` avoids assuming
    // `Vec<u8>` meets `TOKEN_USER`'s alignment requirement.
    let sid = unsafe {
        ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>())
            .User
            .Sid
    };
    let mut sid_wide: *mut u16 = ptr::null_mut();
    // SAFETY: `sid` is a valid SID pointer owned by `buf`; `ConvertSidToStringSidW` allocates
    // a NUL-terminated UTF-16 string freed via `LocalFree`.
    if unsafe { ConvertSidToStringSidW(sid, &mut sid_wide) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _sid_guard = LocalAllocGuard(sid_wide.cast());

    // SAFETY: `sid_wide` is a valid NUL-terminated UTF-16 string allocated by Windows.
    let mut len = 0usize;
    unsafe {
        while *sid_wide.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(sid_wide, len);
        Ok(String::from_utf16_lossy(slice))
    }
}

/// Builds a protected, current-user-only security descriptor (`D:P(A;;FA;;;<SID>)`).
fn build_private_security_descriptor() -> io::Result<LocalAllocGuard> {
    let sid = current_user_sid_string()?;
    let sddl = format!("D:P(A;;FA;;;{sid})");
    let sddl_wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: `sddl_wide` is NUL-terminated UTF-16; on success Windows allocates `sd` with
    // `LocalAlloc`, which `LocalAllocGuard` frees with `LocalFree`.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_wide.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(LocalAllocGuard(sd))
}

/// Creates a brand-new temporary file at `path` with a protected current-user-only DACL
/// and exclusive share mode (`0`), failing with `AlreadyExists` if `path` exists.
pub(super) fn create_private_temp_file(path: &Path) -> io::Result<File> {
    let sd = build_private_security_descriptor()?;
    let wide_path = to_wide_null(path.as_os_str());
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };

    // SAFETY: `wide_path` is NUL-terminated UTF-16 and `sa` points to the live security
    // descriptor owned by `sd`. `CREATE_NEW` ensures we never open an existing file, and
    // share mode `0` prevents concurrent access while writing secrets.
    let handle = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            GENERIC_WRITE,
            0,
            &sa,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `handle` is a newly created, valid Win32 file handle owned solely by us.
    Ok(unsafe { File::from_raw_handle(handle) })
}

/// Win32 `ReplaceFileW` partial-failure codes documented by Microsoft (when `lpBackupFileName` is set):
/// - 1176 (`ERROR_UNABLE_TO_MOVE_REPLACEMENT`): replacement could not be moved; both original
///   `dest` and `temp` remain at their original paths.
/// - 1177 (`ERROR_UNABLE_TO_MOVE_REPLACEMENT_2`): `dest` was moved to `backup` and `temp`
///   could not be moved to `dest`, leaving `dest` missing until `backup` is restored.
const ERROR_UNABLE_TO_MOVE_REPLACEMENT: i32 = 1176;
const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;

fn move_file_write_through(from: &Path, to: &Path) -> io::Result<()> {
    let from_wide = to_wide_null(from.as_os_str());
    let to_wide = to_wide_null(to.as_os_str());
    // SAFETY: `from_wide` and `to_wide` are NUL-terminated UTF-16 paths; omitting
    // `MOVEFILE_REPLACE_EXISTING` prevents clobbering a concurrently created file.
    let ok = unsafe { MoveFileExW(from_wide.as_ptr(), to_wide.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Testable core of Windows replacement with explicit backup-file recovery for
/// `ReplaceFileW` partial failures (errors 1176 and 1177).
pub(super) fn replace_file_with<R, M>(
    temp: &Path,
    dest: &Path,
    backup: &Path,
    dest_existed: bool,
    do_replace: R,
    restore_backup: M,
) -> io::Result<()>
where
    R: FnOnce(&Path, &Path, &Path) -> io::Result<()>,
    M: FnOnce(&Path, &Path) -> io::Result<()>,
{
    if !dest_existed {
        return move_file_write_through(temp, dest);
    }

    match do_replace(dest, temp, backup) {
        Ok(()) => {
            // `ReplaceFileW` moved the previous `dest` to `backup`; remove it so no stale
            // key-bearing backup remains beside `config.json`.
            if let Err(e) = std::fs::remove_file(backup) {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("Failed to remove temporary config backup file: {e}");
                }
            }
            Ok(())
        }
        Err(err) => {
            match err.raw_os_error() {
                Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT) => {
                    // With a backup path, both `dest` and `temp` normally remain intact; if a
                    // partial move left `dest` missing and `backup` present, restore it.
                    if !dest.exists() && backup.exists() {
                        if let Err(restore_err) = restore_backup(backup, dest) {
                            log::warn!(
                                "Failed to restore config backup after ReplaceFileW error 1176: {restore_err}"
                            );
                        }
                    } else if backup.exists() {
                        let _ = std::fs::remove_file(backup);
                    }
                }
                Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) => {
                    // Original `dest` was moved to `backup` and `temp` could not move into `dest`.
                    // Restore `backup` back to `dest` so previous keys are never lost.
                    if !dest.exists() && backup.exists() {
                        if let Err(restore_err) = restore_backup(backup, dest) {
                            log::warn!(
                                "Failed to restore config backup after ReplaceFileW error 1177: {restore_err}"
                            );
                        }
                    } else if backup.exists() {
                        let _ = std::fs::remove_file(backup);
                    }
                }
                _ => {
                    if !dest.exists() && backup.exists() {
                        let _ = restore_backup(backup, dest);
                    } else if backup.exists() {
                        let _ = std::fs::remove_file(backup);
                    }
                }
            }
            Err(err)
        }
    }
}

/// Replaces `dest` with `temp` on Windows:
/// - When `dest_existed` is `true`, uses `ReplaceFileW(dest, temp, backup, 0, ...)` with a
///   sibling backup path so the destination's existing DACL is preserved and partial
///   replacement failures (1176/1177) can restore the original file rather than losing keys.
/// - When `dest_existed` is `false`, uses `MoveFileExW(..., MOVEFILE_WRITE_THROUGH)`
///   without `MOVEFILE_REPLACE_EXISTING`, moving the privately-ACL'd temp file into place.
pub(super) fn replace_file(temp: &Path, dest: &Path, dest_existed: bool) -> io::Result<()> {
    let backup_name = format!(
        ".config.json.{}.bak",
        hex::encode(rand::random::<[u8; 8]>())
    );
    let backup = dest
        .parent()
        .map(|p| p.join(&backup_name))
        .unwrap_or_else(|| Path::new(&backup_name).to_path_buf());

    replace_file_with(
        temp,
        dest,
        &backup,
        dest_existed,
        |dest, temp, backup| {
            let dest_wide = to_wide_null(dest.as_os_str());
            let temp_wide = to_wide_null(temp.as_os_str());
            let backup_wide = to_wide_null(backup.as_os_str());
            // SAFETY: all three paths are NUL-terminated UTF-16; flags `0` enforces strict
            // ACL/metadata preservation per Microsoft documentation.
            let ok = unsafe {
                ReplaceFileW(
                    dest_wide.as_ptr(),
                    temp_wide.as_ptr(),
                    backup_wide.as_ptr(),
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        },
        move_file_write_through,
    )
}

#[cfg(test)]
pub(super) fn read_dacl_sddl(path: &Path) -> io::Result<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

    let wide_path = to_wide_null(path.as_os_str());
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: `wide_path` is NUL-terminated UTF-16; on `ERROR_SUCCESS`, Windows allocates `sd`
    // with `LocalAlloc`, freed by `LocalAllocGuard`.
    let status = unsafe {
        GetNamedSecurityInfoW(
            wide_path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let _sd_guard = LocalAllocGuard(sd);

    let mut sddl_wide: *mut u16 = ptr::null_mut();
    // SAFETY: `sd` is a valid security descriptor owned by `_sd_guard`; Windows allocates
    // `sddl_wide` with `LocalAlloc`, freed by `_str_guard`.
    if unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut sddl_wide,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _str_guard = LocalAllocGuard(sddl_wide.cast());

    let mut len = 0usize;
    // SAFETY: `sddl_wide` is a valid NUL-terminated UTF-16 string.
    unsafe {
        while *sddl_wide.add(len) != 0 {
            len += 1;
        }
        Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
            sddl_wide, len,
        )))
    }
}

#[cfg(test)]
pub(super) fn set_dacl_sddl(path: &Path, sddl: &str) -> io::Result<()> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Security::Authorization::{SetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, ACL, DACL_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION,
    };

    let sddl_wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: `sddl_wide` is NUL-terminated UTF-16; `sd` is freed by `LocalAllocGuard`.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_wide.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _sd_guard = LocalAllocGuard(sd);

    let mut dacl_present = 0i32;
    let mut dacl: *mut ACL = ptr::null_mut();
    let mut dacl_defaulted = 0i32;
    // SAFETY: `sd` is valid and owned by `_sd_guard`; `dacl` borrows from `sd`.
    if unsafe { GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut dacl, &mut dacl_defaulted) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }

    let mut wide_path = to_wide_null(path.as_os_str());
    // SAFETY: `wide_path` is mutable NUL-terminated UTF-16 and `dacl` is valid while `_sd_guard` lives.
    let status = unsafe {
        SetNamedSecurityInfoW(
            wide_path.as_mut_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            dacl,
            ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}
