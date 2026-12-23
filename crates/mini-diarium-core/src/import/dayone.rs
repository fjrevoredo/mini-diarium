use super::json_stream::{only_once, parse_error, read_object, EntryList, Root, TagNames};
use super::{extract_title_and_text, AddEntry, ImportReader, ImportedEntry};
use crate::db::queries::DiaryEntry;
use serde::de::MapAccess;
use serde::Deserialize;

/// Day One JSON export format
///
/// Day One exports use a specific JSON structure:
/// - Root object with "entries" array
/// - Each entry has creationDate (ISO 8601), text (full content)
/// - Text may contain title in first line or first paragraph
/// - Timezone info included in ISO timestamp
///
/// Example:
/// ```json
/// {
///   "entries": [
///     {
///       "creationDate": "2024-01-15T14:30:00Z",
///       "text": "My Day\n\nThis was a great day...",
///       "timeZone": "America/New_York"
///     }
///   ]
/// }
/// ```
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DayOneEntry {
    /// ISO 8601 timestamp with timezone
    creation_date: String,

    /// Full entry text (may include title in first line/paragraph).
    /// Day One omits this key entirely for entries with no text content
    /// (e.g. a blank entry), so it must default rather than fail parsing.
    #[serde(default)]
    text: String,

    /// Missing for an entry without tags.
    #[serde(default)]
    tags: TagNames,
}

const FORMAT: &str = "Day One JSON";

struct DayOneFile<'a, 'b> {
    add: &'a mut AddEntry<'b>,
    entries: bool,
}

impl Root for DayOneFile<'_, '_> {
    fn member<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error> {
        if key != "entries" {
            return Ok(false);
        }
        only_once(&mut self.entries, "entries")?;
        map.next_value_seed(EntryList::new(self.add, to_entry))?;
        Ok(true)
    }
}

/// Reads a Day One JSON export and gives each entry to `add`.
pub(crate) fn read_dayone_json(input: ImportReader, add: &mut AddEntry) -> Result<(), String> {
    let mut file = DayOneFile {
        add,
        entries: false,
    };
    read_object(input, FORMAT, &mut file)?;
    if !file.entries {
        return Err(parse_error(FORMAT, "missing field `entries`"));
    }
    Ok(())
}

/// Splits the content into title and text, and takes the date from the creation timestamp.
fn to_entry(entry: DayOneEntry) -> Option<ImportedEntry> {
    // Day One omits "text" for blank entries; skip rather than importing an empty entry.
    if entry.text.trim().is_empty() {
        return None;
    }
    let (title, text) = extract_title_and_text(&entry.text);
    let timestamp = parse_iso8601_to_timestamp(&entry.creation_date).unwrap_or_default();
    let tags = entry.tags.0;
    let entry = DiaryEntry {
        id: 0,
        // Without a valid timestamp the date stays empty, and `import::prepare_entry` refuses
        // the import.
        date: parse_iso8601_to_date(&entry.creation_date).unwrap_or_default(),
        title,
        word_count: text.split_whitespace().count() as i32,
        text: super::escape_plain_text(&text),
        date_created: timestamp.clone(),
        date_updated: timestamp,
        metadata: None,
        locked: false,
    };
    Some(ImportedEntry { entry, tags })
}

/// Parse ISO 8601 timestamp to YYYY-MM-DD date string
///
/// Handles various ISO 8601 formats:
/// - 2024-01-15T14:30:00Z (UTC)
/// - 2024-01-15T14:30:00+05:00 (with timezone offset)
/// - 2024-01-15T14:30:00.123Z (with milliseconds)
///
/// Converts to local date based on timezone offset.
fn parse_iso8601_to_date(iso_str: &str) -> Option<String> {
    // Parse using chrono
    use chrono::{DateTime, Utc};

    let dt = iso_str.parse::<DateTime<Utc>>().ok()?;

    // Format as YYYY-MM-DD
    Some(dt.format("%Y-%m-%d").to_string())
}

/// Parse ISO 8601 timestamp to standard timestamp format
///
/// Converts ISO 8601 to our standard format: YYYY-MM-DD HH:MM:SS
fn parse_iso8601_to_timestamp(iso_str: &str) -> Option<String> {
    use chrono::{DateTime, Utc};

    let dt = iso_str.parse::<DateTime<Utc>>().ok()?;

    // Format as YYYY-MM-DD HH:MM:SS (UTC)
    Some(dt.format("%Y-%m-%d %H:%M:%S").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<Vec<DiaryEntry>, String> {
        super::super::parse(read_dayone_json, json)
    }

    #[test]
    fn test_parse_basic_dayone_json() {
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T14:30:00Z",
                    "text": "My Great Day\n\nThis was a wonderful day with lots of activities."
                }
            ]
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);

        let entry = &entries[0];
        assert_eq!(entry.date, "2024-01-15");
        assert_eq!(entry.title, "My Great Day");
        assert_eq!(
            entry.text,
            "This was a wonderful day with lots of activities."
        );
        assert_eq!(entry.word_count, 9);
        assert!(entry.date_created.starts_with("2024-01-15"));
    }

    #[test]
    fn test_parse_dayone_with_timezone() {
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T14:30:00+05:00",
                    "text": "Evening Entry\n\nWritten in the evening.",
                    "timeZone": "Asia/Karachi"
                }
            ]
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].date, "2024-01-15");
    }

    #[test]
    fn test_parse_dayone_multiple_entries() {
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T10:00:00Z",
                    "text": "Morning\n\nStarted the day early."
                },
                {
                    "creationDate": "2024-01-16T20:00:00Z",
                    "text": "Evening\n\nEnded the day late."
                }
            ]
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[1].date, "2024-01-16");
    }

    #[test]
    fn test_extract_title_paragraph_break() {
        let (title, text) = extract_title_and_text("First Paragraph\n\nSecond paragraph here.");
        assert_eq!(title, "First Paragraph");
        assert_eq!(text, "Second paragraph here.");
    }

    #[test]
    fn test_extract_title_line_break() {
        let (title, text) = extract_title_and_text("Single Line Title\nBody text here.");
        assert_eq!(title, "Single Line Title");
        assert_eq!(text, "Body text here.");
    }

    #[test]
    fn test_extract_title_long_content() {
        let long_text = "a".repeat(150);
        let (title, text) = extract_title_and_text(&long_text);
        assert_eq!(title.len(), 100);
        assert_eq!(text.len(), 50);
    }

    #[test]
    fn test_extract_title_short_content() {
        let (title, text) = extract_title_and_text("Just a short note");
        assert_eq!(title, "Just a short note");
        assert_eq!(text, "");
    }

    #[test]
    fn test_extract_title_empty() {
        let (title, text) = extract_title_and_text("");
        assert_eq!(title, "");
        assert_eq!(text, "");
    }

    #[test]
    fn test_parse_iso8601_utc() {
        let result = parse_iso8601_to_date("2024-01-15T14:30:00Z");
        assert_eq!(result.unwrap(), "2024-01-15");
    }

    #[test]
    fn test_parse_iso8601_with_offset() {
        let result = parse_iso8601_to_date("2024-01-15T14:30:00+05:00");
        assert_eq!(result.unwrap(), "2024-01-15");
    }

    #[test]
    fn test_parse_iso8601_with_milliseconds() {
        let result = parse_iso8601_to_date("2024-01-15T14:30:00.123Z");
        assert_eq!(result.unwrap(), "2024-01-15");
    }

    #[test]
    fn test_parse_iso8601_invalid() {
        let result = parse_iso8601_to_date("not-a-date");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_invalid_json() {
        let result = parse("not valid json");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to parse Day One JSON"));
    }

    #[test]
    fn test_entry_missing_text_key_is_skipped_not_a_parse_error() {
        // Day One omits "text" entirely for blank entries (issue #294).
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T14:30:00Z"
                },
                {
                    "creationDate": "2024-01-16T10:00:00Z",
                    "text": "Kept\n\nThis entry has content."
                }
            ]
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].date, "2024-01-16");
        assert_eq!(entries[0].title, "Kept");
    }

    #[test]
    fn test_entry_with_blank_text_is_skipped() {
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T14:30:00Z",
                    "text": "   "
                }
            ]
        }"#;

        let entries = parse(json).unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn test_parse_dayone_sample_fixture() {
        // Real-world-shaped fixture (issue #294): mixes normal entries with a
        // blank entry that omits "text" entirely and one with whitespace-only
        // text, plus fields Day One includes that we don't import (timeZone,
        // starred) to prove they're safely ignored. `pipeline/tests.rs` checks the tags.
        let json = include_str!("../../test-fixtures/dayone-sample.json");
        let result = parse(json);

        assert!(result.is_ok(), "Failed to parse dayone-sample.json");

        let entries = result.unwrap();
        assert_eq!(
            entries.len(),
            2,
            "Expected 2 importable entries out of 4 (2 are blank and skipped)"
        );

        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].title, "First Entry");
        assert_eq!(entries[0].text, "This is the body of the first entry.");

        assert_eq!(entries[1].date, "2024-01-17");
        assert_eq!(entries[1].title, "Second Entry");
        assert_eq!(entries[1].text, "This is the body of the second entry.");
    }

    #[test]
    fn test_word_count_calculation() {
        let json = r#"{
            "entries": [
                {
                    "creationDate": "2024-01-15T14:30:00Z",
                    "text": "Title\n\nOne two three four five words."
                }
            ]
        }"#;

        let entries = parse(json).unwrap();
        assert_eq!(entries[0].word_count, 6);
    }
}
