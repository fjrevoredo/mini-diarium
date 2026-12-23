use crate::commands::auth::with_unlocked_db;
use crate::db::{self, DatabaseConnection, DiaryEntry};
pub use crate::export::PrintLabels;
use log::{debug, info};
use tauri::AppHandle;

/// Export result containing the number of entries exported
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExportResult {
    pub entries_exported: usize,
    pub file_path: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PrintResult {
    pub entries_exported: usize,
    pub html: String,
}

pub(crate) fn fetch_entries(
    db: &DatabaseConnection,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> Result<Vec<DiaryEntry>, String> {
    if date_from.is_none() && date_to.is_none() {
        db::get_all_entries(db)
    } else {
        db::get_entries_in_range(db, date_from, date_to)
    }
}

/// Generates print-optimized HTML for one or more entries; caller triggers window.print()
#[tauri::command]
pub async fn print_entries(
    date_from: Option<String>,
    date_to: Option<String>,
    labels: PrintLabels,
    app: AppHandle,
) -> Result<PrintResult, String> {
    if labels.months.len() != 12 {
        return Err("labels.months must have exactly 12 entries".to_string());
    }
    info!("Starting print export");
    super::run_journal_command(app, move |journal| {
        with_unlocked_db(journal, |db| {
            let entries = fetch_entries(db, date_from.as_deref(), date_to.as_deref())?;
            let entries = db::resolve_image_refs_in_entries(db, entries)?;
            let tags = db::get_tags_names_map(db)?;
            let attachments = db::get_attachments_map(db)?;
            let entries_exported = entries.len();
            let generated_at = chrono::Utc::now().format("%Y-%m-%d").to_string();
            debug!("Generating print HTML for {} entries", entries_exported);
            let html_output = crate::export::generate_print_html(
                entries,
                &tags,
                &attachments,
                &generated_at,
                &labels,
            );
            info!("Print HTML generated: {} entries", entries_exported);
            Ok(PrintResult {
                entries_exported,
                html: html_output,
            })
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use crate::db::{self, create_database, DiaryEntry};

    fn create_test_entry(date: &str, title: &str, text: &str) -> DiaryEntry {
        let now = chrono::Utc::now().to_rfc3339();
        DiaryEntry {
            id: 1,
            date: date.to_string(),
            title: title.to_string(),
            text: text.to_string(),
            word_count: db::count_words(text),
            date_created: now.clone(),
            date_updated: now,
            metadata: None,
            locked: false,
        }
    }

    #[test]
    fn test_fetch_entries_returns_all_when_no_dates() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        db::insert_entry(&db, &create_test_entry("2024-01-01", "A", "text a")).unwrap();
        db::insert_entry(&db, &create_test_entry("2024-06-15", "B", "text b")).unwrap();

        let result = super::fetch_entries(&db, None, None).unwrap();
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_fetch_entries_filters_by_date_range() {
        let tmp = tempfile::Builder::new().suffix(".db").tempfile().unwrap();
        let db = create_database(tmp.path().to_str().unwrap(), "test".to_string()).unwrap();
        db::insert_entry(&db, &create_test_entry("2024-01-01", "Jan", "text")).unwrap();
        db::insert_entry(&db, &create_test_entry("2024-06-15", "Jun", "text")).unwrap();
        db::insert_entry(&db, &create_test_entry("2024-12-31", "Dec", "text")).unwrap();

        let result = super::fetch_entries(&db, Some("2024-01-01"), Some("2024-06-30")).unwrap();
        assert_eq!(result.len(), 2);
    }
}
