//! A journal for the tests of all exporters. Compiled only under `cfg(test)`.

use super::run::{run_export, run_export_with, ExportEntry, ExportJournal, ExportRequest};
use super::AttachmentsMap;
use crate::db::queries::EntryMetadata;
use crate::db::{
    add_attachment_to_entry, add_tag_to_entry, create_database, create_tag,
    insert_entry_with_images, DatabaseConnection, DiaryEntry,
};

use crate::disk::DiskGuard;
use crate::plugin::ExportPlugin;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PNG_A: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGM4IQcEJwAHIwIJ5FiIOQAAAABJRU5ErkJggg==";
const PNG_B: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

pub(crate) fn entry(date: &str, title: &str, text: &str) -> DiaryEntry {
    DiaryEntry {
        id: 0,
        date: date.into(),
        title: title.into(),
        text: text.into(),
        word_count: crate::db::count_words(text),
        date_created: "2024-01-01T12:00:00Z".into(),
        date_updated: "2024-01-02T12:00:00Z".into(),
        metadata: None,
        locked: false,
    }
}

/// Entries with tags, attachments, pictures, a font, no title, no content and a shared date.
/// The order of the dates differs from the order of the ids.
pub(crate) fn journal() -> DatabaseConnection {
    let db = create_database(":memory:", "test".to_string()).unwrap();
    let picture = |data: &str| format!(r#"<img src="data:image/png;base64,{data}" alt="">"#);
    let add = |entry: DiaryEntry| insert_entry_with_images(&db, &entry).unwrap();
    let set_text = |id: i64, text: &str| {
        let mut stored = crate::db::get_entry_by_id(&db, id).unwrap().unwrap();
        stored.text = text.replace("PICTURES", &stored.text);
        crate::db::update_entry(&db, &stored).unwrap();
        let sql = "UPDATE entries SET date_updated = '2024-01-02T12:00:00Z' WHERE id = ?1";
        db.conn().execute(sql, [id]).unwrap();
    };

    let late = add(entry(
        "2024-02-10",
        r#"Quotes " and \ and é"#,
        &format!("<p>{}</p><p>{}</p>", picture(PNG_A), picture(PNG_B)),
    ));
    let first = add(entry("2024-01-05", "Morning", &picture(PNG_A)));
    let mut styled = entry(
        "2024-01-05",
        "",
        "<ul><li>one</li><li>two <strong>bold</strong></li></ul>",
    );
    styled.metadata = Some(EntryMetadata {
        font_family: Some("Georgia".into()),
        font_size: Some(16.0),
    });
    add(styled);
    add(entry("2024-02-01", "", ""));
    let evening = add(entry(
        "2024-01-05",
        "Evening",
        "<h2>Head</h2><p>Text\nwith a line</p>",
    ));

    for (name, entries) in [
        ("work", vec![first, late]),
        ("Alpha", vec![late, first, evening]),
    ] {
        let tag = create_tag(&db, name).unwrap();
        for entry in entries {
            add_tag_to_entry(&db, entry, tag.id).unwrap();
        }
    }
    let report = add_attachment_to_entry(&db, first, "Report [v1].pdf", b"%PDF first").unwrap();
    let notes = add_attachment_to_entry(&db, late, "notes.txt", b"some notes").unwrap();
    add_attachment_to_entry(&db, late, "clip.mp4", &[7; 3000]).unwrap();
    let reference = |id: i64| format!(r#"<span data-attachment-ref="{id}"></span>"#);
    set_text(
        first,
        &format!("<p>See {} here</p>PICTURES", reference(report.id)),
    );
    set_text(
        late,
        &format!(
            r#"<p>{} and {} and <a href="https://example.com">link</a></p>PICTURES"#,
            reference(notes.id),
            reference(99)
        ),
    );
    db
}

/// What the exporters read for these entries.
pub(crate) fn export_entries(
    entries: Vec<DiaryEntry>,
    tags: &HashMap<i64, Vec<String>>,
    attachments: &AttachmentsMap,
) -> Vec<ExportEntry> {
    let dates: Vec<String> = entries.iter().map(|e| e.date.clone()).collect();
    let on_day = |to: usize, date: &String| dates[..to].iter().filter(|d| *d == date).count();
    entries
        .into_iter()
        .enumerate()
        .map(|(i, entry)| ExportEntry {
            tags: tags.get(&entry.id).cloned().unwrap_or_default(),
            attachments: attachments.get(&entry.id).cloned().unwrap_or_default(),
            day_position: on_day(i, &entry.date) as u32,
            day_entries: on_day(dates.len(), &entry.date) as u32,
            entry,
        })
        .collect()
}

/// An open journal that an export can use while the test changes it.
pub(crate) struct OpenJournal {
    pub(crate) db: Mutex<DatabaseConnection>,
    /// The export must not write to a path that contains this text.
    pub(crate) refused: Mutex<Option<&'static str>>,
}

impl OpenJournal {
    pub(crate) fn new(db: DatabaseConnection) -> Arc<Self> {
        Arc::new(Self {
            db: Mutex::new(db),
            refused: Mutex::new(None),
        })
    }
}

impl ExportJournal for OpenJournal {
    fn with_journal(
        &self,
        step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
    ) -> Result<(), String> {
        step(&self.db.lock().unwrap())
    }

    fn check_destination(&self, path: &Path) -> Result<(), String> {
        let refused = *self.refused.lock().unwrap();
        match refused {
            Some(text) if path.to_string_lossy().contains(text) => Err("refused".to_string()),
            _ => Ok(()),
        }
    }
}

/// Exports the complete journal and returns the text of the file.
pub(crate) fn export_text(
    plugin: &dyn ExportPlugin,
    db: DatabaseConnection,
) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("export");
    let request = ExportRequest {
        file: &file,
        date_from: None,
        date_to: None,
    };
    run_export(plugin, &request, OpenJournal::new(db), Arc::default())?;
    Ok(std::fs::read_to_string(file).unwrap())
}

/// Exports to a disk that has space at the start and is full after that.
pub(crate) fn export_to_a_disk_that_fills(
    plugin: &dyn ExportPlugin,
    file: &Path,
    db: DatabaseConnection,
) -> Result<usize, String> {
    let request = ExportRequest {
        file,
        date_from: None,
        date_to: None,
    };
    let watch = |path: &Path| {
        let reads = AtomicUsize::new(0);
        let free = move |_: &Path| match reads.fetch_add(1, Ordering::Relaxed) {
            0 => Some(u64::MAX),
            _ => Some(0),
        };
        DiskGuard::with_source(path, Box::new(free))
    };
    let journal = OpenJournal::new(db);
    run_export_with(plugin, &request, journal, Arc::default(), Box::new(watch))
}
