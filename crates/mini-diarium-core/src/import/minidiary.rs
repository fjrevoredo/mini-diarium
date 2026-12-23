use super::json_stream::{only_once, parse_error, read_object, EntryList, Root, TagNames};
use super::{AddEntry, ImportReader, ImportedEntry};
use crate::db::queries::{count_words, DiaryEntry, EntryMetadata};
use serde::de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

const FORMAT: &str = "JSON";

/// An entry of the older Mini Diary format, where the date is the key.
#[derive(Deserialize)]
struct MiniDiaryEntry {
    /// Human-readable, for example `Sun Feb 15 2026 15:15:14 GMT+0100`
    #[serde(rename = "dateUpdated")]
    date_updated: String,
    title: String,
    text: String,
}

/// An entry of the Mini Diarium format, where the entries are a list.
#[derive(Deserialize)]
struct MiniDiariumEntry {
    #[serde(rename = "id")]
    _id: i64,
    date: String,
    title: String,
    text: String,
    #[serde(rename = "dateUpdated", default)]
    date_updated: String,
    #[serde(default)]
    metadata: Option<EntryMetadata>,
    /// Files of early versions have no tags.
    #[serde(default)]
    tags: TagNames,
}

#[derive(Default)]
struct FileState {
    entries: bool,
    /// Whether the entries have the date as key. This format needs a valid header.
    by_date: bool,
    header: Option<Shape>,
}

struct MiniDiaryFile<'a, 'b> {
    add: &'a mut AddEntry<'b>,
    state: FileState,
}

impl Root for MiniDiaryFile<'_, '_> {
    fn member<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error> {
        match key {
            "entries" => {
                only_once(&mut self.state.entries, "entries")?;
                self.state.by_date = map.next_value_seed(Entries(self.add))?;
            }
            "metadata" => {
                let header = map.next_value()?;
                let first = self.state.header.is_none();
                self.state.header = Some(if first { header } else { Shape::Other });
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// Reads a Mini Diary or Mini Diarium JSON file and gives each entry to `add`.
///
/// The type of `entries` decides the format: an object with dates as keys (Mini Diary) or a
/// list (Mini Diarium). The entries come in the order of the file.
pub(crate) fn read_minidiary_json(input: ImportReader, add: &mut AddEntry) -> Result<(), String> {
    let mut file = MiniDiaryFile {
        add,
        state: FileState::default(),
    };
    read_object(input, FORMAT, &mut file)?;
    let state = file.state;
    if !state.entries {
        return Err(parse_error(FORMAT, "missing field `entries`"));
    }
    // The header can come after the entries. An error here still rolls the import back.
    if state.by_date && state.header != Some(Shape::Header) {
        return Err(parse_error(FORMAT, "missing or invalid field `metadata`"));
    }
    Ok(())
}

/// Reads the value of `entries` and returns whether the dates are keys.
struct Entries<'a, 'b>(&'a mut AddEntry<'b>);

impl<'de> DeserializeSeed<'de> for Entries<'_, '_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Entries<'_, '_> {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of entries, or an object with dates as keys")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<bool, A::Error> {
        EntryList::new(self.0, from_mini_diarium).visit_seq(items)?;
        Ok(false)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut items: A) -> Result<bool, A::Error> {
        while let Some((date, entry)) = items.next_entry()? {
            (self.0)(from_mini_diary(date, entry).into()).map_err(A::Error::custom)?;
        }
        Ok(true)
    }
}

fn from_mini_diarium(entry: MiniDiariumEntry) -> Option<ImportedEntry> {
    let now = chrono::Utc::now().to_rfc3339();
    let tags = entry.tags.0;
    let entry = DiaryEntry {
        id: 0,
        date: entry.date,
        title: entry.title,
        word_count: count_words(&entry.text),
        text: entry.text,
        date_updated: Some(entry.date_updated)
            .filter(|date| !date.is_empty())
            .unwrap_or_else(|| now.clone()),
        date_created: now,
        metadata: entry.metadata,
        locked: false,
    };
    Some(ImportedEntry { entry, tags })
}

fn from_mini_diary(date: String, entry: MiniDiaryEntry) -> DiaryEntry {
    let now = chrono::Utc::now().to_rfc3339();
    DiaryEntry {
        id: 0,
        date,
        title: entry.title,
        word_count: count_words(&entry.text),
        text: entry.text,
        date_updated: parse_timestamp(&entry.date_updated).unwrap_or_else(|| now.clone()),
        date_created: now,
        metadata: None,
        locked: false,
    }
}

/// What a JSON value is, without its content. The check of the `metadata` uses this, because it
/// can come before the entries, and only one of the two formats needs it.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Null,
    Text,
    /// An object with a `version`, as `metadata` must be. The names of the application and of
    /// the last change are optional.
    Header,
    Other,
}

impl<'de> Deserialize<'de> for Shape {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ShapeVisitor)
    }
}

struct ShapeVisitor;

impl<'de> Visitor<'de> for ShapeVisitor {
    type Value = Shape;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: Error>(self) -> Result<Shape, E> {
        Ok(Shape::Null)
    }

    fn visit_str<E: Error>(self, _: &str) -> Result<Shape, E> {
        Ok(Shape::Text)
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<Shape, E> {
        Ok(Shape::Other)
    }

    fn visit_i64<E: Error>(self, _: i64) -> Result<Shape, E> {
        Ok(Shape::Other)
    }

    fn visit_u64<E: Error>(self, _: u64) -> Result<Shape, E> {
        Ok(Shape::Other)
    }

    fn visit_f64<E: Error>(self, _: f64) -> Result<Shape, E> {
        Ok(Shape::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Shape, A::Error> {
        while items.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Shape::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Shape, A::Error> {
        let mut version = None;
        let mut names = true;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "version" => version = Some(map.next_value::<Shape>()?),
                "application" | "dateUpdated" => {
                    names &= matches!(map.next_value()?, Shape::Text | Shape::Null);
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(if names && version == Some(Shape::Text) {
            Shape::Header
        } else {
            Shape::Other
        })
    }
}

/// Attempts to parse a human-readable timestamp to ISO 8601
///
/// Example input: "Sun Feb 15 2026 15:15:14 GMT+0100"
/// Returns None if parsing fails
fn parse_timestamp(timestamp: &str) -> Option<String> {
    use chrono::DateTime;

    // Try to parse the timestamp
    // The format is like: "Sun Feb 15 2026 15:15:14 GMT+0100"
    if let Ok(dt) = DateTime::parse_from_rfc2822(timestamp) {
        return Some(dt.to_rfc3339());
    }

    // Try alternative parsing
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(timestamp, "%a %b %d %Y %H:%M:%S") {
        // Convert to UTC
        let utc_dt = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc);
        return Some(utc_dt.to_rfc3339());
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<Vec<DiaryEntry>, String> {
        super::super::parse(read_minidiary_json, json)
    }

    #[test]
    fn test_parse_actual_minidiary_format() {
        let json = r#"{
            "metadata": {
                "application": "Mini Diary",
                "version": "3.3.0",
                "dateUpdated": "Sun Feb 15 2026 15:15:23 GMT+0100"
            },
            "entries": {
                "2024-01-01": {
                    "dateUpdated": "Sun Feb 15 2026 15:15:14 GMT+0100",
                    "title": "First Entry",
                    "text": "This is my first entry."
                },
                "2024-01-02": {
                    "dateUpdated": "Sun Feb 15 2026 15:15:10 GMT+0100",
                    "title": "Second Entry",
                    "text": "This is my second entry."
                }
            }
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 2);

        // Check entries exist (order not guaranteed with HashMap)
        let first = entries.iter().find(|e| e.date == "2024-01-01").unwrap();
        assert_eq!(first.title, "First Entry");
        assert_eq!(first.text, "This is my first entry.");
        assert_eq!(first.word_count, 5); // Auto-calculated
    }

    #[test]
    fn test_parse_minimal_json() {
        let json = r#"{
            "metadata": {
                "version": "3.3.0"
            },
            "entries": {
                "2024-01-01": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "Test",
                    "text": "Test entry"
                }
            }
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].word_count, 2); // Auto-calculated
        assert!(!entries[0].date_created.is_empty()); // Auto-generated
    }

    #[test]
    fn test_parse_invalid_date_format() {
        let json = r#"{
            "metadata": {
                "version": "3.3.0"
            },
            "entries": {
                "01/01/2024": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "Test",
                    "text": "Test"
                }
            }
        }"#;

        let result = parse(json);
        // The entry stays in the list, so the shared check refuses the file.
        assert!(result.is_ok());
        assert!(crate::import::prepare_entries(result.unwrap()).is_err());
    }

    #[test]
    fn test_parse_invalid_json() {
        let json = r#"{ invalid json }"#;

        let result = parse(json);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to parse JSON"));
    }

    #[test]
    fn test_empty_entries() {
        let json = r#"{
            "metadata": {
                "version": "3.3.0"
            },
            "entries": {}
        }"#;

        let result = parse(json);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 0);
    }

    #[test]
    fn test_word_count_calculation() {
        let json = r#"{
            "metadata": {
                "version": "3.3.0"
            },
            "entries": {
                "2024-01-01": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "Test",
                    "text": "One two three four five"
                }
            }
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries[0].word_count, 5);
    }

    #[test]
    fn test_multiple_entries_order() {
        let json = r#"{
            "metadata": {
                "version": "3.3.0"
            },
            "entries": {
                "2024-01-03": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "Third",
                    "text": "Content"
                },
                "2024-01-01": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "First",
                    "text": "Content"
                },
                "2024-01-02": {
                    "dateUpdated": "Sun Feb 15 2026 14:08:04 GMT+0100",
                    "title": "Second",
                    "text": "Content"
                }
            }
        }"#;

        let result = parse(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 3);

        // Verify all entries are present
        assert!(entries.iter().any(|e| e.date == "2024-01-01"));
        assert!(entries.iter().any(|e| e.date == "2024-01-02"));
        assert!(entries.iter().any(|e| e.date == "2024-01-03"));
    }

    #[test]
    fn test_parse_minidiary_array_format_no_metadata() {
        let json = r#"{
            "metadata": { "application": "Mini Diarium", "version": "0.5.0", "exportedAt": "2024-01-10T12:00:00Z" },
            "entries": [
                { "id": 1, "date": "2024-01-01", "title": "Hello", "text": "<p>World</p>", "dateUpdated": "2024-01-01T00:00:00Z", "tags": [] }
            ]
        }"#;

        let result = parse(json).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].date, "2024-01-01");
        assert_eq!(result[0].title, "Hello");
        assert_eq!(result[0].text, "<p>World</p>");
        assert!(result[0].metadata.is_none());
    }

    #[test]
    fn test_parse_minidiary_array_format_with_metadata() {
        let json = r#"{
            "metadata": { "application": "Mini Diarium", "version": "0.5.3", "exportedAt": "2024-01-10T12:00:00Z" },
            "entries": [
                {
                    "id": 2,
                    "date": "2024-02-01",
                    "title": "Styled",
                    "text": "<p>Styled content</p>",
                    "dateUpdated": "2024-02-01T00:00:00Z",
                    "tags": [],
                    "metadata": { "fontFamily": "Merriweather", "fontSize": 18.0 }
                }
            ]
        }"#;

        let result = parse(json).unwrap();
        assert_eq!(result.len(), 1);
        let meta = result[0].metadata.as_ref().unwrap();
        assert_eq!(meta.font_family.as_deref(), Some("Merriweather"));
        assert_eq!(meta.font_size, Some(18.0));
    }

    #[test]
    fn test_parse_minidiary_array_format_backward_compat_no_metadata_field() {
        // Old Mini Diarium exports without metadata field must still import cleanly
        let json = r#"{
            "metadata": { "application": "Mini Diarium", "version": "0.5.0", "exportedAt": "2024-01-10T12:00:00Z" },
            "entries": [
                { "id": 1, "date": "2024-01-05", "title": "Old", "text": "<p>Old entry</p>", "dateUpdated": "2024-01-05T00:00:00Z" }
            ]
        }"#;

        let result = parse(json).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result[0].metadata.is_none());
    }

    const ENTRY: &str = r#"{"dateUpdated":"","title":"T","text":"x"}"#;

    #[test]
    fn dates_as_keys_come_in_file_order_and_need_a_valid_header_anywhere() {
        let entries = format!(r#""entries":{{"2024-01-02":{ENTRY},"2024-01-01":{ENTRY}}}"#);
        let header = r#""metadata":{"version":"3","application":null}"#;
        for json in [
            format!("{{{header},{entries}}}"),
            format!("{{{entries},{header}}}"),
        ] {
            let dates: Vec<_> = parse(&json).unwrap().into_iter().map(|e| e.date).collect();
            assert_eq!(dates, ["2024-01-02", "2024-01-01"]);
        }
        for bad in [
            String::new(),
            format!(",{header},{header}"),
            r#","metadata":{"version":3}"#.to_string(),
            r#","metadata":{}"#.to_string(),
            r#","metadata":null"#.to_string(),
        ] {
            let error = parse(&format!("{{{entries}{bad}}}")).unwrap_err();
            assert!(error.contains("`metadata`"), "{error}");
        }
    }

    #[test]
    fn a_date_that_is_there_twice_gives_two_entries() {
        let json = format!(
            r#"{{"metadata":{{"version":"3"}},"entries":{{"2024-01-02":{ENTRY},"2024-01-02":{ENTRY}}}}}"#
        );
        assert_eq!(parse(&json).unwrap().len(), 2);
    }

    #[test]
    fn a_list_needs_no_header_and_entries_must_exist_once() {
        assert!(parse(r#"{"entries":[],"metadata":3}"#).unwrap().is_empty());
        for (json, message) in [
            (r#"{"metadata":{"version":"1"}}"#, "missing field `entries`"),
            (
                r#"{"entries":[],"entries":[]}"#,
                "duplicate field `entries`",
            ),
            (r#"{"entries":null}"#, "invalid type"),
        ] {
            let error = parse(json).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
    }
}
