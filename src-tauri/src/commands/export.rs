use crate::commands::auth::{parse_confirmed_session, with_unlocked_db, DiaryState};
use crate::commands::destination::ensure_safe_destination;
use crate::db::{self, DatabaseConnection, DiaryEntry};
pub use crate::export::PrintLabels;
use log::{debug, info};
use std::path::Path;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PrintResult {
    pub entries_exported: usize,
    pub html: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_token: Option<String>,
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

/// Generates print-optimized HTML for one or more entries.
///
/// When `session` and `job_id` are supplied (the PDF export flow), registers a backend-owned
/// cross-command job token bound to the initiating session and transition generation, and
/// pre-checks `file_path` against protected journal destinations before reading entries.
#[tauri::command]
pub async fn print_entries(
    date_from: Option<String>,
    date_to: Option<String>,
    labels: PrintLabels,
    session: Option<String>,
    job_id: Option<String>,
    file_path: Option<String>,
    app: AppHandle,
) -> Result<PrintResult, String> {
    if labels.months.len() != 12 {
        return Err("labels.months must have exactly 12 entries".to_string());
    }
    info!("Starting print export");
    super::run_blocking(app, move |app| {
        let state = app.state::<DiaryState>();
        if let Some(ref path) = file_path {
            crate::commands::files::validate_pdf_extension(path)?;
            ensure_safe_destination(Path::new(path), &state)?;
        }

        let expected_session = match session.as_deref() {
            Some(s) => Some(parse_confirmed_session(s)?),
            None => None,
        };

        let token_handle = match (job_id, expected_session) {
            (Some(jid), Some(sid)) => Some(state.jobs.begin_token_job(jid, sid)?),
            (Some(_), None) => return Err("Journal must be unlocked".to_string()),
            (None, _) => None,
        };

        let result = (|| -> Result<PrintResult, String> {
            if let Some((_, ref control)) = token_handle {
                control.check()?;
            }
            with_unlocked_db(&*state, |db| {
                if let Some(expected) = expected_session {
                    if db.session_id() != expected {
                        return Err("Journal selection changed".to_string());
                    }
                }
                if let Some((_, ref control)) = token_handle {
                    control.check()?;
                }
                let entries = fetch_entries(db, date_from.as_deref(), date_to.as_deref())?;
                if let Some((_, ref control)) = token_handle {
                    control.check()?;
                }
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
                    job_token: token_handle.as_ref().map(|(tok, _)| tok.clone()),
                })
            })
        })();

        if result.is_err() {
            if let Some((tok, _)) = token_handle {
                state.jobs.retire_token_job(&tok);
            }
        }
        result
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
