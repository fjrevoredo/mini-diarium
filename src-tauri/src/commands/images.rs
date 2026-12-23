use crate::commands::auth::with_unlocked_db;
use crate::db::{ImageData, ImageSummaryPage, ImageSummarySort};
use tauri::AppHandle;

/// Returns all decrypted images associated with a specific entry.
#[tauri::command]
pub async fn get_entry_images(entry_id: i64, app: AppHandle) -> Result<Vec<ImageData>, String> {
    super::run_editor_command(app, move |state| {
        with_unlocked_db(state, |db| crate::db::get_images_for_entry(db, entry_id))
    })
    .await
}

/// Returns metadata-only image summaries stored in the journal, newest-first.
#[tauri::command]
pub async fn list_journal_image_summaries(
    limit: Option<i64>,
    offset: Option<i64>,
    sort: Option<ImageSummarySort>,
    month: Option<String>,
    app: AppHandle,
) -> Result<ImageSummaryPage, String> {
    super::run_journal_command(app, move |journal| {
        with_unlocked_db(journal, |db| {
            crate::db::list_image_summaries_filtered(db, limit, offset, sort, month.as_deref())
        })
    })
    .await
}

/// Returns one decrypted image by id.
#[tauri::command]
pub async fn get_image_data(image_id: i64, app: AppHandle) -> Result<ImageData, String> {
    super::run_journal_command(app, move |journal| {
        with_unlocked_db(journal, |db| {
            crate::db::get_image_by_id(db, image_id)?
                .ok_or_else(|| format!("No image found with id: {}", image_id))
        })
    })
    .await
}
