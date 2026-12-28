//! One export: it reads one entry at a time and writes to a temporary file, which replaces the
//! selected file only at the end.
//!
//! See `docs/decisions/2026-12-imports-exports-any-size.md`.

use super::output::{Output, WatchDisk};
use crate::db::queries::{list_entry_days, AttachmentSummary, DiaryEntry, EntryDay, EntryFilter};
use crate::db::DatabaseConnection;
use crate::disk::DiskGuard;
use crate::job::JobControl;
use crate::plugin::ExportPlugin;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

const ERR_JOURNAL_CHANGED: &str = "The journal changed during the export";
/// Cancel and the free disk space are checked after each part of a long text.
const PART_BYTES: usize = 1024 * 1024;

/// The open journal and the paths that an export must not overwrite.
pub trait ExportJournal: Send + Sync {
    /// Runs `step` with the journal that was open at the start of the export. Fails if that
    /// journal is no longer open. The caller can lock the journal between two steps.
    fn with_journal(
        &self,
        step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
    ) -> Result<(), String>;

    /// Refuses a path that belongs to a journal or to its backups.
    fn check_destination(&self, path: &Path) -> Result<(), String>;
}

/// An export of all entries, or of one period, to a file. [`run_filtered_export`] has all filters.
///
/// The benchmarks build this type with old and new versions of this crate, so its fields must stay.
pub struct ExportRequest<'a> {
    pub file: &'a Path,
    /// The first and the last day, both included.
    pub date_from: Option<&'a str>,
    pub date_to: Option<&'a str>,
}

/// An entry with everything that an exporter can write. Pictures are Base64 in the text.
pub struct ExportEntry {
    pub entry: DiaryEntry,
    pub tags: Vec<String>,
    /// Names, types and sizes. [`ExportHandle::copy_attachment`] writes the files.
    pub attachments: Vec<AttachmentSummary>,
    /// Position among the exported entries of the same day, from 0.
    pub day_position: u32,
    /// Number of exported entries of the same day.
    pub day_entries: u32,
}

/// The input and the output of an exporter.
///
/// The first error stays: every later call fails with it, and the export does not replace the
/// selected file, also when the exporter ignores the error.
#[derive(Clone)]
pub struct ExportHandle(Arc<Shared>);

struct Shared {
    journal: Arc<dyn ExportJournal>,
    job: Arc<JobControl>,
    stamp: Stamp,
    entries: Mutex<std::vec::IntoIter<EntryDay>>,
    /// Empty after the end of the export.
    output: Mutex<Option<Output>>,
    failed: OnceLock<String>,
}

/// Changes with each write to the journal, from this connection or from another one.
#[derive(Clone, Copy, PartialEq)]
struct Stamp(u64, i64);

impl Stamp {
    fn of(db: &DatabaseConnection) -> Result<Self, String> {
        let version = db
            .conn()
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .map_err(|e| format!("Failed to read the journal state: {e}"))?;
        Ok(Self(db.conn().total_changes(), version))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Exports the entries that `filter` selects to `file`, with `plugin`. Returns the number of
/// entries that the plugin read.
///
/// Fails with [`crate::db::ERR_NO_ENTRIES_MATCH`] when the filter selects nothing.
///
/// After an error the selected file is unchanged, and the temporary files are removed. The
/// exception is an error while the files in `assets/` are replaced, which the message reports.
pub fn run_filtered_export(
    plugin: &dyn ExportPlugin,
    file: &Path,
    filter: &EntryFilter,
    journal: Arc<dyn ExportJournal>,
    job: Arc<JobControl>,
) -> Result<usize, String> {
    let watch_disk = Box::new(DiskGuard::for_file);
    export_with(plugin, file, filter, journal, job, watch_disk)
}

/// [`run_filtered_export`] with only the filter that `request` has.
pub fn run_export(
    plugin: &dyn ExportPlugin,
    request: &ExportRequest,
    journal: Arc<dyn ExportJournal>,
    job: Arc<JobControl>,
) -> Result<usize, String> {
    run_export_with(plugin, request, journal, job, Box::new(DiskGuard::for_file))
}

pub(super) fn run_export_with(
    plugin: &dyn ExportPlugin,
    request: &ExportRequest,
    journal: Arc<dyn ExportJournal>,
    job: Arc<JobControl>,
    watch_disk: WatchDisk,
) -> Result<usize, String> {
    let filter = EntryFilter::range(request.date_from, request.date_to);
    export_with(plugin, request.file, &filter, journal, job, watch_disk)
}

fn export_with(
    plugin: &dyn ExportPlugin,
    file: &Path,
    filter: &EntryFilter,
    journal: Arc<dyn ExportJournal>,
    job: Arc<JobControl>,
    watch_disk: WatchDisk,
) -> Result<usize, String> {
    let handle = ExportHandle::open(file, filter, journal, job, watch_disk)?;
    let result = plugin.export(handle.clone());
    handle.finish(result)
}

impl ExportHandle {
    fn open(
        file: &Path,
        filter: &EntryFilter,
        journal: Arc<dyn ExportJournal>,
        job: Arc<JobControl>,
        watch_disk: WatchDisk,
    ) -> Result<Self, String> {
        job.check()?;
        let mut start = None;
        journal
            .with_journal(&mut |db| {
                let days = list_entry_days(db, filter)?;
                filter.check_count(days.len())?;
                start = Some((Stamp::of(db)?, days));
                Ok(())
            })
            // A lock closes the journal, and that is not the reason that the user must see.
            .map_err(|error| job.check().err().unwrap_or(error))?;
        let (stamp, days) = start.ok_or(ERR_JOURNAL_CHANGED)?;
        let output = Output::create(file, Arc::clone(&journal), watch_disk)?;
        job.set_entries_total(days.len() as u64);
        Ok(Self(Arc::new(Shared {
            journal,
            job,
            stamp,
            entries: Mutex::new(days.into_iter()),
            output: Mutex::new(Some(output)),
            failed: OnceLock::new(),
        })))
    }

    /// The first error of this export, or that it was cancelled.
    pub fn check(&self) -> Result<(), String> {
        self.0.job.check()?;
        self.0.failed.get().map_or(Ok(()), |e| Err(e.clone()))
    }

    /// Makes `error` the result of the export, unless there is an earlier one.
    pub fn fail(&self, error: String) -> String {
        let first = self.0.failed.get_or_init(|| error).clone();
        self.0.job.check().err().unwrap_or(first)
    }

    fn keep_error<T>(&self, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        self.check()?;
        work().map_err(|error| self.fail(error))
    }

    /// Reads from the journal if nothing changed it since the start of the export. Otherwise
    /// the file would hold entries of two different states.
    fn read_journal<T>(
        &self,
        read: impl Fn(&DatabaseConnection) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut result = None;
        self.0.journal.with_journal(&mut |db| {
            if Stamp::of(db)? != self.0.stamp {
                return Err(ERR_JOURNAL_CHANGED.to_string());
            }
            result = Some(read(db)?);
            Ok(())
        })?;
        result.ok_or_else(|| ERR_JOURNAL_CHANGED.to_string())
    }

    /// The next entry, by date and then by age, or `None` after the last one.
    pub fn next_entry(&self) -> Result<Option<ExportEntry>, String> {
        self.keep_error(|| {
            let Some(day) = lock(&self.0.entries).next() else {
                return Ok(None);
            };
            let entry = self.read_journal(|db| read_entry(db, &day))?;
            self.0.job.add_entry();
            Ok(Some(entry))
        })
    }

    /// Adds text to the end of the file.
    pub fn write(&self, text: &str) -> Result<(), String> {
        self.write_bytes(text.as_bytes())
    }

    pub(super) fn write_bytes(&self, bytes: &[u8]) -> Result<(), String> {
        for part in bytes.chunks(PART_BYTES) {
            self.with_output(|output| output.write(part))?;
        }
        Ok(())
    }

    /// Writes the file `name` into the folder `assets` next to the selected file.
    pub(super) fn add_asset(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.with_output(|output| output.add_asset(name, bytes))
    }

    /// Writes an attachment as the file `name` into the folder `assets`.
    pub(super) fn copy_attachment(
        &self,
        entry_id: i64,
        attachment_id: i64,
        name: &str,
    ) -> Result<(), String> {
        let bytes = self.keep_error(|| {
            self.read_journal(|db| {
                crate::db::read_attachment_bytes(db, entry_id, attachment_id)?
                    .ok_or_else(|| "Attachment not found".to_string())
            })
        })?;
        self.add_asset(name, &bytes)
    }

    fn with_output(
        &self,
        work: impl FnOnce(&mut Output) -> Result<(), String>,
    ) -> Result<(), String> {
        self.keep_error(|| match lock(&self.0.output).as_mut() {
            Some(output) => work(output),
            None => Err("The export has ended".to_string()),
        })
    }

    /// Replaces the selected file if there was no error, and ends this handle.
    fn finish(self, result: Result<(), String>) -> Result<usize, String> {
        // Removes the temporary files when it drops.
        let output = lock(&self.0.output).take();
        self.check()?;
        result.map_err(|error| self.fail(error))?;
        let output = output.ok_or("The export has ended")?;
        output
            .commit(&self.0.job)
            .map_err(|error| self.fail(error))?;
        Ok(self.0.job.progress().entries_done as usize)
    }
}

fn read_entry(db: &DatabaseConnection, day: &EntryDay) -> Result<ExportEntry, String> {
    let entry = crate::db::get_entry_by_id(db, day.id)?.ok_or(ERR_JOURNAL_CHANGED)?;
    let entry = crate::db::resolve_image_refs_in_entries(db, vec![entry])?
        .pop()
        .ok_or(ERR_JOURNAL_CHANGED)?;
    let tags = crate::db::get_tags_for_entry(db, day.id)?;
    Ok(ExportEntry {
        entry,
        tags: tags.into_iter().map(|tag| tag.name).collect(),
        attachments: crate::db::list_entry_attachments(db, day.id)?,
        day_position: day.position,
        day_entries: day.count,
    })
}

#[cfg(test)]
mod tests;
