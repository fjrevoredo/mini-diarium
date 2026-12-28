use super::DiaryEntry;
use crate::db::schema::DatabaseConnection;
use rusqlite::params;

/// The error of an export whose filter selects nothing.
pub const ERR_NO_ENTRIES_MATCH: &str = "No entries match the filter";

/// Selects entries. An entry must meet each condition that is set, and `None` sets none.
///
/// An empty list selects no entries, and an unknown field is an error. A mistake in a filter must
/// never export more than the user selected.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct EntryFilter {
    /// The first and the last day (YYYY-MM-DD), both included.
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    /// The entry is of one of these days.
    pub dates: Option<Vec<String>>,
    /// The entry has one or more of these tags.
    pub tag_ids: Option<Vec<i64>>,
}

/// The condition of a filter. Bind the values of [`EntryFilter::values`] in their order.
const FILTER_SQL: &str = "(?1 IS NULL OR date >= ?1)
     AND (?2 IS NULL OR date <= ?2)
     AND (?3 IS NULL OR date IN (SELECT value FROM json_each(?3)))
     AND (?4 IS NULL OR id IN (
         SELECT entry_id FROM entry_tags WHERE tag_id IN (SELECT value FROM json_each(?4))))";

impl EntryFilter {
    pub fn range(date_from: Option<&str>, date_to: Option<&str>) -> Self {
        Self {
            date_from: date_from.map(str::to_owned),
            date_to: date_to.map(str::to_owned),
            ..Self::default()
        }
    }

    /// Fails if there is a filter and it selected no entries. A complete export of an empty
    /// journal is valid.
    pub fn check_count(&self, selected: usize) -> Result<(), String> {
        if selected == 0 && *self != Self::default() {
            return Err(ERR_NO_ENTRIES_MATCH.to_string());
        }
        Ok(())
    }

    /// Dates are compared as text, so each one must have the format of the `date` column.
    fn check_dates(&self) -> Result<(), String> {
        // chrono also accepts signs, spaces and short numbers, such as `+2024-1-10`. As text, that
        // sorts before all dates, so compare with the canonical form.
        let is_date = |date: &String| {
            date.len() == 10
                && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .is_ok_and(|d| d.format("%Y-%m-%d").to_string() == *date)
        };
        let mut dates = self
            .date_from
            .iter()
            .chain(&self.date_to)
            .chain(self.dates.iter().flatten());
        if dates.all(is_date) {
            Ok(())
        } else {
            Err("Invalid date in the filter".to_string())
        }
    }

    /// Lists are JSON, because SQLite limits the number of bound values.
    fn values(&self) -> Result<[Option<String>; 4], String> {
        fn json<T: serde::Serialize>(list: &Option<Vec<T>>) -> Result<Option<String>, String> {
            list.as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|e| format!("Failed to read the filter: {e}"))
        }
        self.check_dates()?;
        Ok([
            self.date_from.clone(),
            self.date_to.clone(),
            json(&self.dates)?,
            json(&self.tag_ids)?,
        ])
    }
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

/// Lists the selected entries by date and then by id, without their content.
pub(crate) fn list_entry_days(
    db: &DatabaseConnection,
    filter: &EntryFilter,
) -> Result<Vec<EntryDay>, String> {
    let failed = |e: rusqlite::Error| format!("Failed to list entries: {e}");
    let [from, to, dates, tags] = filter.values()?;
    let mut stmt = db
        .conn()
        .prepare(&format!(
            "SELECT id,
                    ROW_NUMBER() OVER (PARTITION BY date ORDER BY id) - 1,
                    COUNT(*) OVER (PARTITION BY date)
             FROM entries
             WHERE {FILTER_SQL}
             ORDER BY date, id"
        ))
        .map_err(failed)?;
    let days = stmt
        .query_map(params![from, to, dates, tags], |row| {
            Ok(EntryDay {
                id: row.get(0)?,
                position: row.get(1)?,
                count: row.get(2)?,
            })
        })
        .map_err(failed)?;
    days.collect::<Result<_, _>>().map_err(failed)
}

/// Reads the selected entries by date and then by id.
pub fn get_filtered_entries(
    db: &DatabaseConnection,
    filter: &EntryFilter,
) -> Result<Vec<DiaryEntry>, String> {
    let [from, to, dates, tags] = filter.values()?;
    super::read::select_entries(
        db,
        &format!("WHERE {FILTER_SQL} ORDER BY date, id"),
        params![from, to, dates, tags],
    )
}

#[cfg(test)]
mod tests;
