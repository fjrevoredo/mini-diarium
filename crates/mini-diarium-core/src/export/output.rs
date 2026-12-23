//! The files that an export writes: temporary ones until the end.

use super::run::ExportJournal;
use crate::backup::external::io::flush;
use crate::backup::store::fsync_dir;
use crate::disk::DiskGuard;
use crate::job::JobControl;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BUFFER_BYTES: usize = 256 * 1024;

/// Makes the guard of the volume that holds a file.
pub(super) type WatchDisk = Box<dyn Fn(&Path) -> DiskGuard + Send + Sync>;

fn write_error(error: io::Error) -> String {
    // The error of the system has no path in it.
    format!("Failed to write file: {error}")
}

/// Removes a temporary file or folder when it drops.
struct Temporary(PathBuf);

impl Temporary {
    /// The name shows a user what the file is, if a crash left it.
    fn new(folder: &Path) -> Self {
        let id = hex::encode(rand::random::<[u8; 8]>());
        Self(folder.join(format!("fenmark-incomplete-export-{id}.tmp")))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // Exactly one of the two applies, and neither after the file was renamed.
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) struct Output {
    // The file comes first, because Windows cannot remove an open file.
    file: BufWriter<File>,
    temporary: Temporary,
    target: PathBuf,
    disk: DiskGuard,
    assets: Option<Assets>,
    /// The folder `assets` next to the path that the user selected.
    assets_folder: PathBuf,
    journal: Arc<dyn ExportJournal>,
    watch_disk: WatchDisk,
    /// Of the file that the export replaces.
    #[cfg(unix)]
    old_permissions: Option<fs::Permissions>,
}

struct Assets {
    temporary: Temporary,
    disk: DiskGuard,
    names: Vec<String>,
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

impl Output {
    pub(super) fn create(
        file: &Path,
        journal: Arc<dyn ExportJournal>,
        watch_disk: WatchDisk,
    ) -> Result<Self, String> {
        journal.check_destination(file)?;
        // A rename would replace a link. The user selected the file that it points to.
        let is_link = fs::symlink_metadata(file).is_ok_and(|m| m.is_symlink());
        let target = if is_link {
            fs::canonicalize(file).map_err(write_error)?
        } else {
            file.to_owned()
        };
        let old = fs::metadata(&target).ok();
        if old
            .as_ref()
            .is_some_and(|m| !m.is_file() || m.permissions().readonly())
        {
            return Err("Failed to write file: it is a folder or it is read-only".to_string());
        }
        let temporary = Temporary::new(parent(&target));
        journal.check_destination(&temporary.0)?;
        let opened = create_private(&temporary.0).map_err(write_error)?;
        Ok(Self {
            file: BufWriter::with_capacity(BUFFER_BYTES, opened),
            disk: watch_disk(&temporary.0),
            temporary,
            target,
            assets: None,
            assets_folder: parent(file).join("assets"),
            journal,
            watch_disk,
            #[cfg(unix)]
            old_permissions: old.map(|m| m.permissions()),
        })
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.disk.before_write(bytes.len())?;
        self.file.write_all(bytes).map_err(write_error)
    }

    pub(super) fn add_asset(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if self.assets.is_none() {
            // Also here, because the check at the end comes after a long export.
            self.journal
                .check_destination(&self.assets_folder.join(name))?;
            let temporary = Temporary::new(parent(&self.assets_folder));
            self.journal.check_destination(&temporary.0.join(name))?;
            create_private_folder(&temporary.0).map_err(write_error)?;
            self.assets = Some(Assets {
                disk: (self.watch_disk)(&temporary.0),
                temporary,
                names: Vec::new(),
            });
        }
        let Some(assets) = &mut self.assets else {
            return Ok(());
        };
        assets.disk.before_write(bytes.len())?;
        create_private(&assets.temporary.0.join(name))
            .and_then(|mut file| file.write_all(bytes))
            .map_err(write_error)?;
        assets.names.push(name.to_string());
        Ok(())
    }

    /// Replaces the files in `assets` and then the selected file. Other files in `assets` stay.
    pub(super) fn commit(self, job: &JobControl) -> Result<(), String> {
        // `temporary` lives until the end of this function, so an error removes the file.
        let Self {
            file,
            temporary,
            target,
            assets,
            assets_folder,
            journal,
            #[cfg(unix)]
            old_permissions,
            ..
        } = self;
        let file = file.into_inner().map_err(|e| write_error(e.into_error()))?;
        // Only now, so that no other user can read an export that is not finished.
        #[cfg(unix)]
        if let Some(old) = old_permissions {
            file.set_permissions(old).map_err(write_error)?;
        }
        flush(&file).map_err(write_error)?;
        drop(file);

        // The paths can point to another place than at the start.
        journal.check_destination(&target)?;
        for name in assets.iter().flat_map(|a| &a.names) {
            job.check()?;
            journal.check_destination(&assets_folder.join(name))?;
        }
        job.begin_commit()?;

        let total = assets.as_ref().map_or(0, |a| a.names.len());
        let mut replaced = 0;
        // No name in the message: the name of an attachment is journal content.
        let partly = |replaced: usize, error: io::Error| match replaced {
            0 => write_error(error),
            _ => format!(
                "The export replaced {replaced} of {total} files in the assets folder and then \
                 failed: {error}"
            ),
        };
        if let Some(assets) = &assets {
            fs::create_dir_all(&assets_folder).map_err(write_error)?;
            for name in &assets.names {
                move_file(&assets.temporary.0.join(name), &assets_folder.join(name))
                    .map_err(|e| partly(replaced, e))?;
                replaced += 1;
            }
        }
        fs::rename(&temporary.0, &target).map_err(|e| partly(replaced, e))?;
        fsync_dir(parent(&target));
        Ok(())
    }
}

/// `to` can be on another volume, because the folder `assets` can be a link.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => fs::copy(from, to).map(|_| ()),
        other => other,
    }
}

/// Creates a new file that only this user can read. On Windows the folder decides that.
fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn create_private_folder(path: &Path) -> io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut, reason = "only Unix changes it"))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

#[cfg(test)]
impl Output {
    /// Makes every later write to the disk fail.
    pub(super) fn break_file(&mut self) {
        self.file = BufWriter::with_capacity(0, File::open(&self.temporary.0).unwrap());
    }
}
