use super::reader::read_error;
use super::{extract_title_and_text, text_too_large, AddEntry, ImportReader, MAX_TEXT_BYTES};
use crate::db::queries::DiaryEntry;
use chrono::{Datelike, NaiveDate, Utc};
use log::warn;
use std::io::{self, BufRead, Read};

const DATE_MARK: &str = "\tDate:\t";

/// Reads a Day One TXT export and gives each entry to `add`.
///
/// Day One TXT format splits entries with "\tDate:\t" delimiter. Date format is
/// either the modern `"MMMM D, YYYY at H:MM:SS AM/PM TZ"` or the legacy
/// `"DD MMMM YYYY"` — see [`parse_day_one_date`]. Real exports may also carry
/// additional tab-delimited metadata lines (e.g. `\tWeather:\t...`,
/// `\tLocation:\t...`) directly after the date line; these are skipped rather
/// than imported as content.
///
/// Example:
/// ```text
/// Entry content goes here.
/// This is the first entry.
///
///     Date:    June 24, 2016 at 10:59:06 AM MDT
///     Weather: Clear, 72°F
///
/// Another entry content.
/// Second entry here.
///
///     Date:    16 January 2024
/// ```
///
/// The text before the first date is ignored. It is empty or a header.
pub(crate) fn read_dayone_txt(mut input: ImportReader, add: &mut AddEntry) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let mut after_date = false;
    loop {
        let part = read_part(&mut input)?;
        if after_date {
            if let Some(entry) = to_entry(&part.text, &now) {
                add(entry)?;
            }
        }
        if part.last {
            return Ok(());
        }
        after_date = true;
    }
}

struct Part {
    text: String,
    /// The file ends after this part, not a date mark.
    last: bool,
}

/// Reads up to the next date mark or the end of the file.
fn read_part(input: &mut ImportReader) -> Result<Part, String> {
    let mut bytes = Vec::new();
    let last = loop {
        let room = MAX_TEXT_BYTES + 1 - bytes.len();
        let count = input
            .take(room as u64)
            // The mark ends with a tab.
            .read_until(b'\t', &mut bytes)
            .map_err(read_error)?;
        if bytes.len() > MAX_TEXT_BYTES {
            return Err(text_too_large());
        }
        if count == 0 {
            break true;
        }
        if bytes.ends_with(DATE_MARK.as_bytes()) {
            bytes.truncate(bytes.len() - DATE_MARK.len());
            break false;
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| {
        read_error(io::Error::new(
            io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        ))
    })?;
    Ok(Part { text, last })
}

/// Converts the text after a date mark: the date, metadata lines and the content.
fn to_entry(part: &str, now: &str) -> Option<DiaryEntry> {
    let Some((date_line, rest)) = part.split_once('\n') else {
        warn!("Skipping Day One TXT entry - no content after date");
        return None;
    };
    let (title, text) = extract_title_and_text(&strip_metadata_lines(rest));

    // Blank entries are skipped before parsing the date, so a malformed date
    // on an otherwise-empty entry doesn't fail the whole import.
    if title.is_empty() && text.is_empty() {
        return None;
    }

    Some(DiaryEntry {
        id: 0,
        // Without a valid date it stays empty, and `import::prepare_entry` refuses the import.
        date: parse_day_one_date(date_line.trim()).unwrap_or_default(),
        title,
        word_count: text.split_whitespace().count() as i32,
        text: super::escape_plain_text(&text),
        date_created: now.to_string(),
        date_updated: now.to_string(),
        metadata: None,
        locked: false,
    })
}

/// Parse a Day One per-entry date line.
///
/// Modern Day One exports (per the official guide) use
/// `"MMMM D, YYYY at H:MM:SS AM/PM TZ"` (e.g. `"June 24, 2016 at 10:59:06 AM MDT"`).
/// Only the calendar date is ever needed (`date_created`/`date_updated` are set from
/// the import moment, not from this value), so everything from `" at "` onward —
/// time-of-day and timezone abbreviation — is discarded before parsing.
///
/// Older/legacy exports have been seen using `"DD MMMM YYYY"` (e.g.
/// `"15 January 2024"`, no time-of-day), which is tried as a fallback.
fn parse_day_one_date(date_str: &str) -> Option<String> {
    let date_only = date_str.split(" at ").next().unwrap_or(date_str).trim();

    let parsed_date = NaiveDate::parse_from_str(date_only, "%B %d, %Y")
        .or_else(|_| NaiveDate::parse_from_str(date_only, "%d %B %Y"))
        .ok()?;

    // Convert to YYYY-MM-DD format
    Some(format!(
        "{:04}-{:02}-{:02}",
        parsed_date.year(),
        parsed_date.month(),
        parsed_date.day()
    ))
}

/// Strip leading tab-delimited metadata lines (e.g. `\tWeather:\t...`,
/// `\tLocation:\t...`) that real Day One TXT exports place right after the date
/// line. Any `\tKey:\tValue` shaped line is treated as metadata (no key
/// allowlist), matching the generic pattern independently observed across real
/// exports. Stops at the first line that is neither blank nor metadata-shaped —
/// that's where the actual entry content begins.
///
/// Must run before the block is trimmed as a whole, since trimming first would
/// destroy the leading-tab shape this function matches line by line.
fn strip_metadata_lines(rest: &str) -> String {
    let lines: Vec<&str> = rest.lines().collect();

    let content_start = lines
        .iter()
        .position(|line| {
            let is_metadata = line.starts_with('\t') && line[1..].split_once(":\t").is_some();
            !line.trim().is_empty() && !is_metadata
        })
        .unwrap_or(lines.len());

    lines[content_start..].join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(txt: &str) -> Result<Vec<DiaryEntry>, String> {
        super::super::parse(read_dayone_txt, txt)
    }

    #[test]
    fn test_parse_day_one_date() {
        assert_eq!(parse_day_one_date("15 January 2024").unwrap(), "2024-01-15");
        assert_eq!(
            parse_day_one_date("31 December 2023").unwrap(),
            "2023-12-31"
        );
        assert_eq!(parse_day_one_date("01 March 2024").unwrap(), "2024-03-01");
    }

    #[test]
    fn test_parse_day_one_date_invalid() {
        assert!(parse_day_one_date("2024-01-15").is_none()); // Wrong format
        assert!(parse_day_one_date("32 January 2024").is_none()); // Invalid day
        assert!(parse_day_one_date("15/January/2024").is_none()); // Wrong separator
        assert!(parse_day_one_date("January 15 2024").is_none()); // Wrong order
    }

    #[test]
    fn test_parse_day_one_date_still_rejects_wrong_order() {
        // Neither the modern ("Month D, YYYY") nor legacy ("D Month YYYY") format
        // accepts month-day-year without a comma.
        assert!(parse_day_one_date("January 15 2024").is_none());
    }

    #[test]
    fn test_parse_day_one_date_abbreviated_month() {
        // Chrono's %B accepts both full and abbreviated month names
        assert_eq!(parse_day_one_date("15 Jan 2024").unwrap(), "2024-01-15");
        assert_eq!(parse_day_one_date("31 Dec 2023").unwrap(), "2023-12-31");
    }

    #[test]
    fn test_parse_day_one_date_modern_format() {
        // Official Day One export format: "MMMM D, YYYY at H:MM:SS AM/PM TZ"
        assert_eq!(
            parse_day_one_date("June 24, 2016 at 10:59:06 AM MDT").unwrap(),
            "2016-06-24"
        );
        assert_eq!(
            parse_day_one_date("December 31, 2023 at 11:59:59 PM UTC").unwrap(),
            "2023-12-31"
        );
    }

    #[test]
    fn test_parse_day_one_date_modern_format_no_time() {
        // The " at ..." suffix is optional to parse_day_one_date itself.
        assert_eq!(parse_day_one_date("June 24, 2016").unwrap(), "2016-06-24");
    }

    #[test]
    fn test_parse_day_one_date_modern_format_unpadded_day() {
        assert_eq!(
            parse_day_one_date("June 4, 2016 at 9:00:00 AM MDT").unwrap(),
            "2016-06-04"
        );
    }

    #[test]
    fn test_parse_day_one_date_legacy_format_unpadded_day() {
        assert_eq!(parse_day_one_date("1 March 2024").unwrap(), "2024-03-01");
    }

    #[test]
    fn test_extract_title_and_text_paragraph_break() {
        let content = "First paragraph title\n\nSecond paragraph is the body.";
        let (title, text) = extract_title_and_text(content);
        assert_eq!(title, "First paragraph title");
        assert_eq!(text, "Second paragraph is the body.");
    }

    #[test]
    fn test_extract_title_and_text_line_break() {
        let content = "First line title\nSecond line is body.";
        let (title, text) = extract_title_and_text(content);
        assert_eq!(title, "First line title");
        assert_eq!(text, "Second line is body.");
    }

    #[test]
    fn test_extract_title_and_text_long() {
        let content = "This is a very long entry that exceeds one hundred characters and should be split at the hundred character mark for the title extraction.";
        let (title, text) = extract_title_and_text(content);
        // Title is first 100 chars, trimmed
        assert!(title.len() <= 100);
        assert!(title.starts_with("This is a very long entry"));
        // Text should contain the remainder
        assert!(!text.is_empty());
        assert!(content.ends_with(&text) || content.contains(&text));
    }

    #[test]
    fn test_extract_title_and_text_short() {
        let content = "Short entry";
        let (title, text) = extract_title_and_text(content);
        assert_eq!(title, "Short entry");
        assert_eq!(text, "");
    }

    #[test]
    fn test_extract_title_and_text_empty() {
        let (title, text) = extract_title_and_text("");
        assert_eq!(title, "");
        assert_eq!(text, "");
    }

    #[test]
    fn test_parse_dayone_txt_basic() {
        let txt =
            "Entry before first date (ignored)\n\n\tDate:\t15 January 2024\n\nFirst entry content.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].title, "First entry content.");
        assert_eq!(entries[0].text, "");
    }

    #[test]
    fn test_parse_dayone_txt_multiple_entries() {
        let txt = "\tDate:\t15 January 2024\n\nFirst entry title\n\nFirst entry body.\n\n\tDate:\t16 January 2024\n\nSecond entry title\n\nSecond entry body.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 2);

        assert_eq!(entries[0].date, "2024-01-15");
        assert_eq!(entries[0].title, "First entry title");
        assert_eq!(entries[0].text, "First entry body.");

        assert_eq!(entries[1].date, "2024-01-16");
        assert_eq!(entries[1].title, "Second entry title");
        assert_eq!(entries[1].text, "Second entry body.");
    }

    #[test]
    fn test_parse_dayone_txt_word_count() {
        let txt = "\tDate:\t15 January 2024\n\nTitle here\n\nOne two three four five.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries[0].word_count, 5); // Only counts body, not title
    }

    #[test]
    fn test_parse_dayone_txt_empty() {
        let txt = "";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn test_parse_dayone_txt_no_entries() {
        let txt = "Just some text without any date markers.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn test_parse_dayone_txt_invalid_date() {
        let txt = "\tDate:\t32 January 2024\n\nThis should fail.";
        let result = parse(txt);
        assert_eq!(result.unwrap()[0].date, "");
    }

    #[test]
    fn test_parse_dayone_txt_leap_year() {
        let txt = "\tDate:\t29 February 2024\n\nLeap year entry.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries[0].date, "2024-02-29");
    }

    #[test]
    fn test_parse_dayone_txt_non_leap_year() {
        let txt = "\tDate:\t29 February 2023\n\nThis should fail.";
        let result = parse(txt);
        assert_eq!(result.unwrap()[0].date, "");
    }

    #[test]
    fn test_parse_dayone_txt_skips_entry_with_no_newline_after_date() {
        // A date line with nothing after it at all (no trailing newline) has no
        // content to import and must be skipped, not treated as an error.
        let txt = "\tDate:\t15 January 2024";
        let result = parse(txt);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 0);
    }

    #[test]
    fn test_parse_dayone_txt_no_metadata_lines_unchanged() {
        // No metadata lines present: strip_metadata_lines must be a no-op so this
        // matches parse_dayone_txt_basic's exact pre-change behavior.
        let txt = "\tDate:\t15 January 2024\n\nFirst entry content.";
        let result = parse(txt).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "First entry content.");
        assert_eq!(result[0].text, "");
    }

    #[test]
    fn test_parse_dayone_txt_skips_weather_and_location_metadata() {
        let txt = "\tDate:\tJune 24, 2016 at 10:59:06 AM MDT\n\tWeather:\tClear, 72\u{b0}F\n\tLocation:\tDenver, CO\n\nMorning Walk\n\nIt was a beautiful day.";
        let result = parse(txt).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].date, "2016-06-24");
        assert_eq!(result[0].title, "Morning Walk");
        assert_eq!(result[0].text, "It was a beautiful day.");
        assert!(!result[0].title.contains("Weather"));
        assert!(!result[0].text.contains("Weather"));
        assert!(!result[0].title.contains("Location"));
        assert!(!result[0].text.contains("Location"));
    }

    #[test]
    fn test_parse_dayone_txt_skips_blank_entry() {
        let txt = "\tDate:\t15 January 2024\n\n\n\n\tDate:\t16 January 2024\n\nReal entry.";
        let result = parse(txt).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].date, "2024-01-16");
        assert_eq!(result[0].title, "Real entry.");
    }

    #[test]
    fn test_parse_dayone_txt_blank_entry_with_unparseable_date_is_skipped_not_error() {
        // The blank-content check runs before date parsing, so a malformed date on
        // an otherwise-empty entry is skipped rather than failing the whole import.
        let txt = "\tDate:\tnot a real date\n\n   \n\n\tDate:\t16 January 2024\n\nReal entry.";
        let result = parse(txt);
        assert!(result.is_ok());

        let entries = result.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].date, "2024-01-16");
    }

    #[test]
    fn test_parse_dayone_txt_sample_fixture() {
        // Real-export-shaped fixture: mixes a modern-format entry (with Weather/
        // Location metadata), a legacy-format entry, a leap-year date, and a
        // blank/metadata-only entry that must be skipped.
        let txt = include_str!("../../test-fixtures/dayone-sample.txt");
        let result = parse(txt);

        assert!(result.is_ok(), "Failed to parse dayone-sample.txt");

        let entries = result.unwrap();
        assert_eq!(
            entries.len(),
            3,
            "Expected 3 importable entries (1 blank/metadata-only entry is skipped)"
        );

        assert_eq!(entries[0].date, "2016-06-24");
        assert_eq!(entries[0].title, "Morning Reflections");
        assert!(entries[0].text.starts_with("Started the day"));

        assert_eq!(entries[1].date, "2024-01-16");
        assert_eq!(entries[1].title, "Project Milestone");
        assert!(entries[1].text.starts_with("We finally completed"));

        assert_eq!(entries[2].date, "2024-02-29");
        assert_eq!(entries[2].title, "Leap Year Entry");
        assert!(entries[2].text.starts_with("This is a special entry"));
    }

    #[test]
    fn a_date_mark_and_a_character_across_a_read_boundary_are_kept() {
        for padding in 65_500..65_560 {
            let body = format!("{}ü", "a ".repeat(padding / 2));
            let txt =
                format!("\tDate:\t15 January 2024\n\nT\n\n{body}\n\tDate:\t16 January 2024\n\nU");
            let entries = parse(&txt).unwrap();
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].text, body);
            assert_eq!(entries[1].date, "2024-01-16");
        }
    }

    #[test]
    fn a_text_over_the_limit_is_refused() {
        let txt = |size: usize| format!("\tDate:\t15 January 2024\n{}", "a".repeat(size));
        assert_eq!(parse(&txt(MAX_TEXT_BYTES / 2)).unwrap().len(), 1);
        assert_eq!(parse(&txt(MAX_TEXT_BYTES)).unwrap_err(), text_too_large());
    }

    #[test]
    fn bytes_that_are_not_utf8_are_refused() {
        let input = ImportReader::from_bytes(*b"\tDate:\t15 January 2024\nT\xfc");
        let error = read_dayone_txt(input, &mut |_| Ok(())).unwrap_err();
        assert!(error.contains("valid UTF-8"), "{error}");
    }
}
