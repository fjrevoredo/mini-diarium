//! One import: a thread that reads and checks entries, and a queue to the thread that stores
//! them in one write unit.
//!
//! See `docs/decisions/2026-12-imports-exports-any-size.md`.

use super::{escape_plain_text, prepare_entry, tag_bytes, ImportReader, ImportedEntry};
use crate::db::queries::{insert_entry_with_pictures, with_write_transaction};
#[cfg(any(test, feature = "test-support"))]
use crate::db::DiaryEntry;
use crate::db::{add_tag_to_entry, create_tag, DatabaseConnection};
use crate::disk::DiskGuard;
use crate::job::{JobControl, ERR_CANCELLED};
use crate::plugin::ImportPlugin;
use log::{error, warn};
use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How often a waiting thread looks at the cancel signal.
const POLL: Duration = Duration::from_millis(50);
/// How long the end of an import waits for the reading thread. A read from a network drive can
/// hang much longer. The thread has no key and no connection, so it may end later.
const READER_GRACE: Duration = Duration::from_secs(2);
/// The queue holds this much text, or one entry that is larger.
/// Tests use a small queue, because filling the real one takes long in a debug build.
const QUEUE_BYTES: usize = if cfg!(test) {
    64 * 1024
} else {
    16 * 1024 * 1024
};
/// The largest entry, with its pictures as Base64.
pub(crate) const MAX_ENTRY_BYTES: usize = 256 * 1024 * 1024;

const ERR_READER_FAILED: &str = "The import stopped because of an internal error";

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ImportResult {
    pub entries_imported: usize,
    /// Entries without a title and without text.
    pub entries_skipped: usize,
    /// Empty, except with [`Unreadable::LeaveOut`].
    pub pictures_skipped: Vec<SkippedPicture>,
}

/// A picture that the import left out.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SkippedPicture {
    /// The position of the entry in the file, as in an error message.
    pub entry: usize,
    pub date: String,
    /// The position of the picture in the entry.
    pub picture: usize,
}

/// What an import does with a picture that it cannot read.
#[derive(Clone, Copy)]
pub enum Unreadable<'a> {
    /// End with an error that names the picture.
    Refuse,
    /// Put this note at the place of the picture.
    LeaveOut { note: &'a str },
}

#[derive(Default)]
struct State {
    /// With the position of each entry in the file.
    entries: VecDeque<(usize, ImportedEntry)>,
    bytes: usize,
    seen: usize,
    skipped: usize,
    /// The first error of [`EntrySink::add`]. It ends the import, also when the plugin ignores
    /// it or reports another error.
    refused: Option<String>,
    /// Set once, when the plugin returned.
    finished: Option<Result<(), String>>,
}

struct Queue {
    state: Mutex<State>,
    /// The storing side has ended. Changes under the lock of `state`.
    closed: AtomicBool,
    changed: Condvar,
    job: Arc<JobControl>,
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Code under this lock does not panic between two dependent changes.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, guard: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(guard, POLL)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    fn finish(&self, result: Result<(), String>) {
        self.lock().finished = Some(result);
        self.changed.notify_all();
    }

    fn close(&self) {
        let mut state = self.lock();
        self.closed.store(true, Ordering::SeqCst);
        state.entries.clear();
        drop(state);
        self.changed.notify_all();
    }

    /// The next entry, or `None` after the last one. Only a plugin that returned without an
    /// error gives `None`.
    fn next(&self) -> Result<Option<(usize, ImportedEntry)>, String> {
        let mut state = self.lock();
        loop {
            // First, because a cancel can also make the reading thread fail with an error of
            // its own.
            self.job.check()?;
            if let Some(error) = &state.refused {
                return Err(error.clone());
            }
            if let Some(Err(error)) = &state.finished {
                return Err(error.clone());
            }
            if let Some(entry) = state.entries.pop_front() {
                state.bytes -= size_of(&entry.1);
                self.changed.notify_all();
                return Ok(Some(entry));
            }
            if state.finished.is_some() {
                return Ok(None);
            }
            state = self.wait(state);
        }
    }
}

fn size_of(item: &ImportedEntry) -> usize {
    let tags: usize = item.tags.iter().map(|name| tag_bytes(name)).sum();
    item.entry.title.len() + item.entry.text.len() + tags
}

/// Takes the entries of an importer. Clones give their entries to the same import.
#[derive(Clone)]
pub struct EntrySink(Arc<Queue>);

impl EntrySink {
    /// Fails after a cancel, and after the storing side has ended. Fast enough to call for each
    /// step of a script.
    pub(crate) fn check(&self) -> Result<(), String> {
        self.0.job.check()?;
        if self.0.closed.load(Ordering::SeqCst) {
            return Err(ERR_CANCELLED.to_string());
        }
        Ok(())
    }

    /// Checks and cleans one entry and hands it over. Waits while the storing side is behind.
    ///
    /// The import fails after the first error, whatever the importer does with it.
    pub fn add(&self, entry: impl Into<ImportedEntry>) -> Result<(), String> {
        let position = {
            let mut state = self.0.lock();
            if let Some(error) = &state.refused {
                return Err(error.clone());
            }
            state.seen += 1;
            state.seen
        };
        self.check_and_push(entry.into(), position)
            .inspect_err(|error| {
                self.0
                    .lock()
                    .refused
                    .get_or_insert_with(|| error.to_owned());
                self.0.changed.notify_all();
            })
    }

    fn check_and_push(&self, mut item: ImportedEntry, position: usize) -> Result<(), String> {
        if size_of(&item) > MAX_ENTRY_BYTES {
            return Err(format!(
                "Entry {position} of the import is too large. Maximum supported size is {} MB. \
                 Nothing was imported.",
                MAX_ENTRY_BYTES / 1_048_576
            ));
        }
        item.entry = prepare_entry(item.entry, position)?;
        if item.entry.title.trim().is_empty() && item.entry.text.trim().is_empty() {
            self.0.lock().skipped += 1;
            return Ok(());
        }
        item.tags.retain(|name| !name.trim().is_empty());
        let size = size_of(&item);
        let mut state = self.0.lock();
        loop {
            self.check()?;
            if state.bytes == 0 || state.bytes + size <= QUEUE_BYTES {
                state.bytes += size;
                state.entries.push_back((position, item));
                self.0.changed.notify_all();
                return Ok(());
            }
            state = self.0.wait(state);
        }
    }
}

/// A started import. Dropping it stops the reading thread and waits for it, but not longer than
/// [`READER_GRACE`]: release the journal before the drop.
pub struct ImportRun {
    queue: Arc<Queue>,
    reader_ended: mpsc::Receiver<()>,
}

impl ImportRun {
    /// Starts to read `path` on its own thread.
    pub fn start(
        plugin: Arc<dyn ImportPlugin>,
        path: &Path,
        job: Arc<JobControl>,
    ) -> Result<Self, String> {
        let path = path.to_owned();
        let queue = Arc::new(Queue {
            state: Mutex::default(),
            closed: AtomicBool::new(false),
            changed: Condvar::new(),
            job,
        });
        let sink = EntrySink(Arc::clone(&queue));
        let (ended, reader_ended) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("import-reader".to_string())
            .spawn(move || {
                let _ended = ended;
                let queue = Arc::clone(&sink.0);
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let reader = ImportReader::open(&path, Arc::clone(&queue.job))?;
                    plugin.import(reader, sink)
                }));
                queue.finish(result.unwrap_or_else(|_| {
                    // Without the payload, which can hold text of the file.
                    error!("The reading thread of an import panicked");
                    Err(ERR_READER_FAILED.to_string())
                }));
            })
            .map_err(|e| format!("Failed to start the import: {e}"))?;
        Ok(Self {
            queue,
            reader_ended,
        })
    }

    /// Stores all entries as one write unit. After an error or a cancel the journal is
    /// unchanged, so a second try makes no duplicates.
    pub fn store(
        &self,
        db: &DatabaseConnection,
        unreadable: Unreadable,
    ) -> Result<ImportResult, String> {
        let journal = Path::new(db.conn().path().unwrap_or_default());
        self.store_with(db, unreadable, DiskGuard::for_file(journal))
    }

    fn store_with(
        &self,
        db: &DatabaseConnection,
        unreadable: Unreadable,
        mut disk: DiskGuard,
    ) -> Result<ImportResult, String> {
        let result = with_write_transaction(db, || {
            let mut entries_imported = 0;
            let mut pictures_skipped = Vec::new();
            let mut tag_ids = HashMap::new();
            while let Some((position, item)) = self.queue.next()? {
                disk.before_write(size_of(&item))?;
                let ImportedEntry { entry, tags } = item;
                let mut refused = false;
                let mut on_unreadable = |picture, reason| match unreadable {
                    Unreadable::Refuse => {
                        refused = true;
                        Err(format!(
                            "Picture {picture} of entry {position} ({}) of the import cannot be \
                         read. {reason}",
                            entry.date
                        ))
                    }
                    Unreadable::LeaveOut { note } => {
                        pictures_skipped.push(SkippedPicture {
                            entry: position,
                            date: entry.date.clone(),
                            picture,
                        });
                        Ok(format!("<em>[{}]</em>", escape_plain_text(note)))
                    }
                };
                let stored = insert_entry_with_pictures(db, &entry, &mut on_unreadable);
                let entry_id = stored.inspect_err(|e| {
                    // The message about a picture has the date of the entry.
                    if !refused {
                        error!("Import error: {}", e);
                    }
                })?;
                store_tags(db, &self.queue.job, entry_id, tags, &mut tag_ids)?;
                entries_imported += 1;
                self.queue.job.add_entry();
            }
            self.queue.job.begin_commit()?;
            Ok(ImportResult {
                entries_imported,
                entries_skipped: self.queue.lock().skipped,
                pictures_skipped,
            })
        });
        self.queue.close();
        result
    }
}

/// Gives the entry its tags. `ids` holds the tags that this import used before.
fn store_tags(
    db: &DatabaseConnection,
    job: &JobControl,
    entry_id: i64,
    names: Vec<String>,
    ids: &mut HashMap<String, i64>,
) -> Result<(), String> {
    for name in names {
        job.check()?;
        // As `create_tag` compares names, so that there is one item for each tag.
        let key = name.trim().to_lowercase();
        let tag_id = match ids.get(&key) {
            Some(id) => *id,
            None => {
                let id = create_tag(db, &name)?.id;
                ids.insert(key, id);
                id
            }
        };
        add_tag_to_entry(db, entry_id, tag_id)?;
    }
    Ok(())
}

impl Drop for ImportRun {
    fn drop(&mut self) {
        self.queue.close();
        if self.reader_ended.recv_timeout(READER_GRACE) == Err(mpsc::RecvTimeoutError::Timeout) {
            warn!("The reading thread of an import did not end in time");
        }
    }
}

/// Runs an importer on `input` and returns its checked entries, without the tags.
#[cfg(any(test, feature = "test-support"))]
pub fn collect_entries(
    plugin: &dyn ImportPlugin,
    input: ImportReader,
) -> Result<Vec<DiaryEntry>, String> {
    let queue = Arc::new(Queue {
        state: Mutex::default(),
        closed: AtomicBool::new(false),
        changed: Condvar::new(),
        job: Arc::default(),
    });
    let mut entries = Vec::new();
    std::thread::scope(|scope| {
        let sink = EntrySink(Arc::clone(&queue));
        scope.spawn(|| queue.finish(plugin.import(input, sink)));
        while let Some((_, item)) = queue.next().inspect_err(|_| queue.close())? {
            entries.push(item.entry);
        }
        Ok(entries)
    })
}

#[cfg(test)]
mod tests;
