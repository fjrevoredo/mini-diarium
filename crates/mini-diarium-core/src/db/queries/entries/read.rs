use super::{DiaryEntry, EntryMetadata};
use crate::db::schema::DatabaseConnection;
use rusqlite::params;

// Shared column projection for all entry queries.
const ENTRY_SELECT: &str =
    "SELECT id, date, title_encrypted, text_encrypted, word_count, date_created, date_updated, \
     entry_metadata_encrypted, locked FROM entries";

type EntryRow = (
    i64,
    String,
    Vec<u8>,
    Vec<u8>,
    i32,
    String,
    String,
    Option<Vec<u8>>,
    bool,
);

fn row_to_entry(db: &DatabaseConnection, row: EntryRow) -> Result<DiaryEntry, String> {
    let (
        id,
        date,
        title_enc,
        text_enc,
        word_count,
        date_created,
        date_updated,
        metadata_enc,
        locked,
    ) = row;
    let title = crate::db::queries::decrypt_utf8(db.key(), &title_enc, "title")?;
    let text = crate::db::queries::decrypt_utf8(db.key(), &text_enc, "text")?;
    let metadata = match metadata_enc {
        Some(enc) => {
            let json = crate::db::queries::decrypt_utf8(db.key(), &enc, "entry_metadata")?;
            Some(
                serde_json::from_str::<EntryMetadata>(&json)
                    .map_err(|e| format!("Failed to parse entry metadata: {}", e))?,
            )
        }
        None => None,
    };
    Ok(DiaryEntry {
        id,
        date,
        title,
        text,
        word_count,
        date_created,
        date_updated,
        metadata,
        locked,
    })
}

/// Retrieves all entries for a given date, newest-first (ORDER BY id DESC)
///
/// # Arguments
/// * `db` - Database connection with encryption key
/// * `date` - The date of the entries to retrieve (YYYY-MM-DD)
///
/// # Returns
/// A vector of DiaryEntry (possibly empty if no entries exist for this date)
pub fn get_entries_by_date(db: &DatabaseConnection, date: &str) -> Result<Vec<DiaryEntry>, String> {
    let mut stmt = db
        .conn()
        .prepare(&format!(
            "{} WHERE date = ?1 ORDER BY id DESC",
            ENTRY_SELECT
        ))
        .map_err(|e| format!("Failed to prepare statement: {}", e))?;

    let raw: Vec<EntryRow> = stmt
        .query_map(params![date], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<Vec<u8>>>(7)?,
                row.get::<_, bool>(8)?,
            ))
        })
        .map_err(|e| format!("Failed to query entries: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read row: {}", e))?;

    raw.into_iter().map(|row| row_to_entry(db, row)).collect()
}

/// Retrieves a single entry by its id
///
/// # Arguments
/// * `db` - Database connection with encryption key
/// * `id` - The id of the entry to retrieve
///
/// # Returns
/// `Some(DiaryEntry)` if found, `None` otherwise
pub fn get_entry_by_id(db: &DatabaseConnection, id: i64) -> Result<Option<DiaryEntry>, String> {
    let result = db.conn().query_row(
        &format!("{} WHERE id = ?1", ENTRY_SELECT),
        params![id],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<Vec<u8>>>(7)?,
                row.get::<_, bool>(8)?,
            ))
        },
    );

    match result {
        Ok(row) => Ok(Some(row_to_entry(db, row)?)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("Database error: {}", e)),
    }
}

/// Retrieves all dates that have entries (distinct)
///
/// # Arguments
/// * `db` - Database connection
///
/// # Returns
/// A vector of date strings (YYYY-MM-DD) sorted chronologically
pub fn get_all_entry_dates(db: &DatabaseConnection) -> Result<Vec<String>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT DISTINCT date FROM entries ORDER BY date ASC")
        .map_err(|e| format!("Failed to prepare statement: {}", e))?;

    let dates = stmt
        .query_map([], |row| row.get(0))
        .map_err(|e| format!("Failed to query dates: {}", e))?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| format!("Failed to collect dates: {}", e))?;

    Ok(dates)
}

/// Retrieves and decrypts all diary entries in a single query (avoids N+1)
///
/// # Arguments
/// * `db` - Database connection with encryption key
///
/// # Returns
/// A vector of all diary entries sorted chronologically (date ASC, id ASC)
pub fn get_all_entries(db: &DatabaseConnection) -> Result<Vec<DiaryEntry>, String> {
    let mut stmt = db
        .conn()
        .prepare(&format!("{ENTRY_SELECT} ORDER BY date ASC, id ASC"))
        .map_err(|e| format!("Failed to prepare query: {e}"))?;
    let mut entries = Vec::new();
    visit_rows(db, &mut stmt, [], &|| false, &mut |entry| {
        entries.push(entry)
    })?;
    Ok(entries)
}

/// Newest dates first, preserving ascending ids within ties. A single mixed-order
/// scan makes SQLite buffer an entire day's encrypted rows in a temporary B-tree.
/// Both cursors use idx_entries_date and share one read snapshot.
pub(crate) fn visit_search_entries(
    db: &DatabaseConnection,
    cancelled: impl Fn() -> bool,
    mut visit: impl FnMut(DiaryEntry),
) -> Result<(), String> {
    let mut dates = db
        .conn()
        .prepare("SELECT DISTINCT date FROM entries ORDER BY date DESC")
        .map_err(|e| format!("Failed to prepare dates: {e}"))?;
    let mut stmt = db
        .conn()
        .prepare(&format!("{ENTRY_SELECT} WHERE date = ?1 ORDER BY id ASC"))
        .map_err(|e| format!("Failed to prepare query: {e}"))?;
    let days = dates
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to query dates: {e}"))?;
    for day in days {
        let date = day.map_err(|e| format!("Failed to read date: {e}"))?;
        visit_rows(db, &mut stmt, [date], &cancelled, &mut visit)?;
    }
    Ok(())
}

fn visit_rows(
    db: &DatabaseConnection,
    stmt: &mut rusqlite::Statement<'_>,
    params: impl rusqlite::Params,
    cancelled: &impl Fn() -> bool,
    visit: &mut impl FnMut(DiaryEntry),
) -> Result<(), String> {
    let rows = stmt
        .query_map(params, |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<Vec<u8>>>(7)?,
                row.get::<_, bool>(8)?,
            ))
        })
        .map_err(|e| format!("Failed to query entries: {}", e))?;
    for row in rows {
        if cancelled() {
            return Err("Search cancelled".into());
        }
        visit(row_to_entry(
            db,
            row.map_err(|e| format!("Failed to read row: {e}"))?,
        )?);
    }
    Ok(())
}

/// The place of one entry in an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EntryDay {
    pub(crate) id: i64,
    /// Position among the listed entries of the same day, from 0.
    pub(crate) position: u32,
    /// Number of listed entries of the same day.
    pub(crate) count: u32,
}

/// Lists entries by date and then by id, without their content. Both dates are included.
pub(crate) fn list_entry_days(
    db: &DatabaseConnection,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> Result<Vec<EntryDay>, String> {
    let failed = |e: rusqlite::Error| format!("Failed to list entries: {e}");
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id,
                    ROW_NUMBER() OVER (PARTITION BY date ORDER BY id) - 1,
                    COUNT(*) OVER (PARTITION BY date)
             FROM entries
             WHERE (?1 IS NULL OR date >= ?1) AND (?2 IS NULL OR date <= ?2)
             ORDER BY date, id",
        )
        .map_err(failed)?;
    let days = stmt
        .query_map(params![date_from, date_to], |row| {
            Ok(EntryDay {
                id: row.get(0)?,
                position: row.get(1)?,
                count: row.get(2)?,
            })
        })
        .map_err(failed)?;
    days.collect::<Result<_, _>>().map_err(failed)
}

pub fn get_entries_in_range(
    db: &DatabaseConnection,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> Result<Vec<DiaryEntry>, String> {
    let mut sql = String::from(ENTRY_SELECT);
    let mut param_values: Vec<String> = Vec::new();
    let mut has_where = false;

    if let Some(from) = date_from {
        sql.push_str(" WHERE date >= ?");
        param_values.push(from.to_string());
        has_where = true;
    }
    if let Some(to) = date_to {
        if has_where {
            sql.push_str(" AND");
        } else {
            sql.push_str(" WHERE");
        }
        sql.push_str(" date <= ?");
        param_values.push(to.to_string());
    }
    sql.push_str(" ORDER BY date ASC, id ASC");

    let params_refs: Vec<&dyn rusqlite::ToSql> = param_values
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();

    let mut stmt = db
        .conn()
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare query: {}", e))?;

    let raw: Vec<EntryRow> = stmt
        .query_map(params_refs.as_slice(), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<Vec<u8>>>(7)?,
                row.get::<_, bool>(8)?,
            ))
        })
        .map_err(|e| format!("Failed to query entries: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read row: {}", e))?;

    raw.into_iter().map(|row| row_to_entry(db, row)).collect()
}

#[cfg(test)]
mod tests;
