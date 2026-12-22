use crate::db::queries::DiaryEntry;
use chrono::Utc;
use serde::Deserialize;

/// Root structure of a jrnl JSON export
#[derive(Debug, Deserialize)]
struct JrnlJson {
    entries: Vec<JrnlEntry>,
    #[allow(dead_code)] // jrnl JSON schema field; the tags summary is not used by Mini Diarium
    tags: serde_json::Value,
}

/// Individual jrnl entry
#[derive(Debug, Deserialize)]
struct JrnlEntry {
    title: String,
    body: String,
    date: String, // Format: "YYYY-MM-DD"
    #[allow(dead_code)] // jrnl JSON schema field; format "HH:MM" — only the date is imported
    time: String,
    #[allow(dead_code)]
    // jrnl JSON schema field; required for Serde deserialization but tags are not imported
    tags: Vec<String>,
    #[allow(dead_code)]
    // jrnl JSON schema field; required for Serde deserialization but starred status is not imported
    starred: bool,
}

/// Parse a jrnl JSON export file into a list of DiaryEntry objects.
///
/// jrnl format:
/// ```json
/// {
///   "tags": { "@tag": 1 },
///   "entries": [
///     {
///       "title": "Entry title",
///       "body": "Entry body text",
///       "date": "2020-06-28",
///       "time": "18:22",
///       "tags": ["@work"],
///       "starred": false
///     }
///   ]
/// }
/// ```
///
/// # Arguments
///
/// * `json` - JSON string from jrnl export
///
/// # Returns
///
/// * `Ok(Vec<DiaryEntry>)` - Successfully parsed entries
/// * `Err(String)` - Parse error message
pub fn parse_jrnl_json(json: &str) -> Result<Vec<DiaryEntry>, String> {
    let jrnl_data: JrnlJson =
        serde_json::from_str(json).map_err(|e| format!("Failed to parse jrnl JSON: {}", e))?;

    let mut diary_entries = Vec::new();
    let now = Utc::now().to_rfc3339();

    for entry in jrnl_data.entries {
        // Calculate word count from body only (title is separate)
        let word_count = entry.body.split_whitespace().count() as i32;

        diary_entries.push(DiaryEntry {
            id: 0,
            date: pad_date(entry.date),
            title: entry.title,
            text: super::escape_plain_text(&entry.body),
            word_count,
            date_created: now.clone(),
            date_updated: now.clone(),
            metadata: None,
            locked: false,
        });
    }

    Ok(diary_entries)
}

/// Adds the missing zeros to a date such as `2024-1-5`. Any other text stays as it is, and
/// `import::prepare_entries` refuses it when it is not a date.
fn pad_date(date: String) -> String {
    // chrono also accepts a sign and spaces before a number.
    let plain = date.chars().all(|c| c.is_ascii_digit() || c == '-');
    match chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d") {
        Ok(parsed) if plain => parsed.format("%Y-%m-%d").to_string(),
        _ => date,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_jrnl_json_basic() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "First Entry",
                    "body": "This is my first journal entry.",
                    "date": "2024-01-15",
                    "time": "09:30",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);

        let entry = &entries[0];
        assert_eq!(entry.date, "2024-01-15");
        assert_eq!(entry.title, "First Entry");
        assert_eq!(entry.text, "This is my first journal entry.");
        assert_eq!(entry.word_count, 6);
    }

    #[test]
    fn test_parse_jrnl_json_multiple_entries() {
        let json = r#"{
            "tags": {
                "@work": 1,
                "@personal": 1
            },
            "entries": [
                {
                    "title": "Morning Thoughts",
                    "body": "Started the day with coffee.",
                    "date": "2024-01-15",
                    "time": "08:00",
                    "tags": ["@personal"],
                    "starred": false
                },
                {
                    "title": "Work Update",
                    "body": "Completed the project on time.",
                    "date": "2024-01-16",
                    "time": "17:30",
                    "tags": ["@work"],
                    "starred": true
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 2);

        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].title, "Morning Thoughts");
        assert_eq!(entries[0].text, "Started the day with coffee.");

        assert_eq!(entries[1].date, "2024-01-16");
        assert_eq!(entries[1].title, "Work Update");
        assert_eq!(entries[1].text, "Completed the project on time.");
    }

    #[test]
    fn test_parse_jrnl_json_empty_title() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "",
                    "body": "Entry without a title.",
                    "date": "2024-01-15",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "");
        assert_eq!(entries[0].text, "Entry without a title.");
    }

    #[test]
    fn test_parse_jrnl_json_empty_body() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "Just a Title",
                    "body": "",
                    "date": "2024-01-15",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Just a Title");
        assert_eq!(entries[0].text, "");
        assert_eq!(entries[0].word_count, 0);
    }

    #[test]
    fn test_parse_jrnl_json_word_count() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "Word Count Test",
                    "body": "One two three four five six seven eight nine ten.",
                    "date": "2024-01-15",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries[0].word_count, 10);
    }

    #[test]
    fn test_parse_jrnl_json_invalid_date_format() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "Invalid Date",
                    "body": "The import must refuse this.",
                    "date": "2024/01/15",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                },
                {
                    "title": "Valid Entry",
                    "body": "This should be imported.",
                    "date": "2024-01-16",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        // The entry stays in the list, so the shared check refuses the file.
        let entries = result.unwrap();
        assert_eq!(entries.len(), 2);
        assert!(crate::import::prepare_entries(entries).is_err());
    }

    #[test]
    fn test_parse_jrnl_json_empty_entries() {
        let json = r#"{
            "tags": {},
            "entries": []
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn test_parse_jrnl_json_malformed_json() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "Incomplete
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to parse jrnl JSON"));
    }

    #[test]
    fn test_parse_jrnl_json_missing_required_field() {
        let json = r#"{
            "tags": {},
            "entries": [
                {
                    "title": "Missing Body Field",
                    "date": "2024-01-15",
                    "time": "10:00",
                    "tags": [],
                    "starred": false
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_pad_date() {
        for (date, expected) in [
            ("2024-01-15", "2024-01-15"),
            ("2024-1-5", "2024-01-05"),
            ("2024-2-31", "2024-2-31"),
            ("not-a-date", "not-a-date"),
            ("+2024-1-5", "+2024-1-5"),
        ] {
            assert_eq!(pad_date(date.to_string()), expected);
        }
    }

    #[test]
    fn test_parse_jrnl_json_with_tags() {
        let json = r#"{
            "tags": {
                "@work": 2,
                "@personal": 1
            },
            "entries": [
                {
                    "title": "Tagged Entry",
                    "body": "This entry has tags.",
                    "date": "2024-01-15",
                    "time": "10:00",
                    "tags": ["@work", "@personal"],
                    "starred": true
                }
            ]
        }"#;

        let result = parse_jrnl_json(json);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        // Tags are not imported, but shouldn't cause errors
        assert_eq!(entries[0].title, "Tagged Entry");
        assert_eq!(entries[0].text, "This entry has tags.");
    }

    #[test]
    fn test_parse_jrnl_sample_fixture() {
        // Test with the actual fixture file to ensure real-world format works
        let json = include_str!("../../test-fixtures/jrnl-sample.json");
        let result = parse_jrnl_json(json);

        assert!(result.is_ok(), "Failed to parse jrnl-sample.json");

        let entries = result.unwrap();
        assert_eq!(entries.len(), 3, "Expected 3 entries in sample fixture");

        // Verify first entry
        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].title, "First Day");
        assert!(entries[0].text.contains("Started using jrnl"));

        // Verify second entry
        assert_eq!(entries[1].date, "2024-01-16");
        assert_eq!(entries[1].title, "Project Meeting");

        // Verify third entry
        assert_eq!(entries[2].date, "2024-01-17");
        assert_eq!(entries[2].title, "Weekend Plans");
    }
}
