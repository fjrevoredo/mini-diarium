//! Journals and pictures for the benchmarks.

use base64::{engine::general_purpose::STANDARD, Engine};
use mini_diarium_core::db::{
    count_words, create_database, create_database_auto, insert_entry, insert_entry_with_images,
    read_content_counts, DatabaseConnection, DiaryEntry,
};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use tempfile::TempDir;

pub const DEVICE_KEY: [u8; 32] = [7; 32];
/// Ten years with one entry on each day.
pub const ENTRIES: usize = 3_650;
/// About 40 MB.
const PICTURES: usize = 340;
/// 800 x 600 pixels, 120 KB. Larger than a thumbnail, so the core makes one.
const PICTURE: &[u8] = include_bytes!("picture.jpg");

/// Text of the editor with about 200 words. `search/all_match` looks for "authentication" in it.
pub const REALISTIC_HTML: &str = concat!(
    "<h2>Morning Reflection</h2>",
    "<p>Today was a <strong>productive</strong> session. I managed to focus deeply on the ",
    "implementation without too many interruptions. The new architecture is starting to ",
    "<em>click</em>, and I feel confident about the direction we are heading.</p>",
    "<h2>Key Accomplishments</h2>",
    "<ul>",
    "<li>Finished the <strong>authentication</strong> refactor — the new slot-based approach is much cleaner.</li>",
    "<li>Wrote comprehensive tests for the <em>edge cases</em> in the key derivation path.</li>",
    "<li>Reviewed open pull requests and left detailed feedback on three of them.</li>",
    "</ul>",
    "<p>There are still a few rough edges to address. The error messages from the crypto layer need ",
    "sanitizing before they reach the UI. I made a note to tackle that first thing tomorrow, ",
    "before the weekly sync.</p>",
    "<h2>Tomorrow</h2>",
    "<p>Start with the <strong>error sanitization</strong> task, then move to the calendar component ",
    "refactor. If time allows, revisit the export format specification to make sure it is ",
    "backward-compatible with older versions of the app.</p>"
);

pub fn entry(date: String, text: String) -> DiaryEntry {
    let time = "2024-01-01T00:00:00Z".to_string();
    DiaryEntry {
        id: 0,
        date,
        title: "Bench entry".to_string(),
        word_count: count_words(&text),
        text,
        date_created: time.clone(),
        date_updated: time,
        metadata: None,
        locked: false,
    }
}

/// A different date for each `index`: 28 days in each month.
pub fn date(index: usize) -> String {
    let (year, day_of_year) = (2010 + index / 336, index % 336);
    format!(
        "{year}-{:02}-{:02}",
        day_of_year / 28 + 1,
        day_of_year % 28 + 1
    )
}

pub fn memory_journal() -> DatabaseConnection {
    create_database_auto(":memory:", &DEVICE_KEY).unwrap()
}

fn fill_with_text(db: &DatabaseConnection) {
    for index in 0..ENTRIES {
        insert_entry(db, &entry(date(index), REALISTIC_HTML.to_string())).unwrap();
    }
}

/// [`ENTRIES`] entries in memory. It is without a disk, so a query shows only its CPU time.
pub fn text_journal() -> DatabaseConnection {
    let db = memory_journal();
    fill_with_text(&db);
    db
}

/// A new folder in `FENMARK_BENCH_DIR`, or in the temporary folder of the system.
pub fn folder() -> TempDir {
    let mut builder = tempfile::Builder::new();
    builder.prefix("fenmark-bench-");
    match std::env::var_os("FENMARK_BENCH_DIR") {
        Some(parent) => builder.tempdir_in(parent).unwrap(),
        None => builder.tempdir().unwrap(),
    }
}

/// A journal file. The fields drop in this order, so the file closes before its folder goes.
pub struct JournalFile {
    pub db: DatabaseConnection,
    pub path: PathBuf,
    pub folder: TempDir,
}

impl JournalFile {
    fn with_device_key() -> Self {
        let folder = folder();
        let path = folder.path().join("diary.db");
        let db = create_database_auto(&path, &DEVICE_KEY).unwrap();
        Self { db, path, folder }
    }

    pub fn text() -> Self {
        let journal = Self::with_device_key();
        fill_with_text(&journal.db);
        journal
    }

    pub fn pictures() -> Self {
        let journal = Self::with_device_key();
        for index in 0..PICTURES {
            let text = format!("{REALISTIC_HTML}{}", picture_html(index as u64));
            insert_entry_with_images(&journal.db, &entry(date(index), text)).unwrap();
        }
        assert_pictures(&journal.db, PICTURES);
        journal
    }

    pub fn size(&self) -> u64 {
        std::fs::metadata(&self.path).unwrap().len()
    }
}

/// An empty, closed journal file that opens with `DEVICE_KEY`.
pub fn device_key_journal() -> (TempDir, PathBuf) {
    let folder = folder();
    let path = folder.path().join("diary.db");
    create_database_auto(&path, &DEVICE_KEY).unwrap();
    (folder, path)
}

/// An empty, closed journal file and its password. The password is different in each process,
/// so the source has none. The time of the key derivation does not depend on its value.
pub fn password_journal() -> (TempDir, PathBuf, String) {
    let folder = folder();
    let path = folder.path().join("diary.db");
    let password = format!("{:016x}", RandomState::new().build_hasher().finish());
    create_database(&path, password.clone()).unwrap();
    (folder, path, password)
}

/// An `<img>` with a picture that is different for each `number`. The core stores equal pictures
/// only one time. Image decoders ignore bytes after the end of a JPEG file.
pub fn picture_html(number: u64) -> String {
    let bytes = [PICTURE, &number.to_le_bytes()].concat();
    format!(
        "<img src=\"data:image/jpeg;base64,{}\">",
        STANDARD.encode(bytes)
    )
}

pub fn assert_pictures(db: &DatabaseConnection, expected: usize) {
    let stored = read_content_counts(db).unwrap().images;
    assert_eq!(stored, expected as i64, "wrong number of stored pictures");
}
