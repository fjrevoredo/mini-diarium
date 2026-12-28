use super::super::test_support::*;
use super::super::*;
use super::*;
use crate::db::queries::{add_tag_to_entry, create_tag};
use crate::db::test_journal;

/// Two entries on 2024-01-10, and one on each of three later days. Returns the ids of the tags
/// "work" (first and last entry), "trip" (second and last entry) and "unused".
fn tagged_journal() -> (DatabaseConnection, [i64; 3]) {
    let db = test_journal();
    let ids: Vec<i64> = [
        "2024-01-10",
        "2024-01-10",
        "2024-02-15",
        "2024-03-20",
        "2024-04-05",
    ]
    .iter()
    .map(|date| insert_entry(&db, &create_test_entry(date)).unwrap())
    .collect();
    let tags = ["work", "trip", "unused"].map(|name| create_tag(&db, name).unwrap().id);
    for (entry, tag) in [(0, 0), (4, 0), (1, 1), (4, 1)] {
        add_tag_to_entry(&db, ids[entry], tags[tag]).unwrap();
    }
    (db, tags)
}

/// The selected entries as numbers from 1, in the order of `tagged_journal`.
fn select(db: &DatabaseConnection, filter: &EntryFilter) -> Vec<i64> {
    let entries: Vec<i64> = get_filtered_entries(db, filter)
        .unwrap()
        .iter()
        .map(|entry| entry.id)
        .collect();
    let days = list_entry_days(db, filter).unwrap();
    assert_eq!(days.iter().map(|day| day.id).collect::<Vec<_>>(), entries);
    entries
}

fn dates(dates: &[&str]) -> EntryFilter {
    EntryFilter {
        dates: Some(dates.iter().map(|date| date.to_string()).collect()),
        ..EntryFilter::default()
    }
}

fn tags(tag_ids: &[i64]) -> EntryFilter {
    EntryFilter {
        tag_ids: Some(tag_ids.to_vec()),
        ..EntryFilter::default()
    }
}

#[test]
fn a_range_includes_both_ends() {
    let (db, _) = tagged_journal();
    for (from, to, expected) in [
        (None, None, vec![1, 2, 3, 4, 5]),
        (Some("2024-02-15"), None, vec![3, 4, 5]),
        (None, Some("2024-02-15"), vec![1, 2, 3]),
        (Some("2024-02-15"), Some("2024-03-20"), vec![3, 4]),
        (Some("2025-01-01"), Some("2025-12-31"), vec![]),
    ] {
        assert_eq!(select(&db, &EntryFilter::range(from, to)), expected);
    }
}

#[test]
fn single_dates_do_not_need_to_be_adjacent() {
    let (db, _) = tagged_journal();
    let filter = dates(&["2024-03-20", "2024-01-10", "2024-01-10", "2023-01-01"]);
    assert_eq!(select(&db, &filter), [1, 2, 4]);
}

#[test]
fn an_entry_needs_one_of_the_tags_and_is_listed_once() {
    let (db, [work, trip, unused]) = tagged_journal();
    assert_eq!(select(&db, &tags(&[work])), [1, 5]);
    assert_eq!(select(&db, &tags(&[work, trip])), [1, 2, 5]);
    assert!(select(&db, &tags(&[unused])).is_empty());
}

#[test]
fn tags_and_dates_must_both_match() {
    let (db, [work, ..]) = tagged_journal();
    let mut filter = tags(&[work]);
    filter.dates = Some(vec!["2024-01-10".into(), "2024-02-15".into()]);
    assert_eq!(select(&db, &filter), [1]);
    // Entry 2 of the same day is not selected, so it does not count.
    let day = list_entry_days(&db, &filter).unwrap()[0];
    assert_eq!((day.position, day.count), (0, 1));

    let mut filter = EntryFilter::range(Some("2024-02-01"), None);
    filter.tag_ids = Some(vec![work]);
    assert_eq!(select(&db, &filter), [5]);
}

#[test]
fn an_empty_list_selects_nothing() {
    let (db, _) = tagged_journal();
    assert!(select(&db, &dates(&[])).is_empty());
    assert!(select(&db, &tags(&[])).is_empty());
}

#[test]
fn a_list_can_be_longer_than_the_limit_of_bound_values() {
    let (db, [work, ..]) = tagged_journal();
    let many: Vec<i64> = (1000..41_000).chain([work]).collect();
    assert_eq!(select(&db, &tags(&many)), [1, 5]);
}

#[test]
fn a_wrong_date_is_an_error() {
    let (db, _) = tagged_journal();
    let wrong_dates = [
        "",
        "2024-1-10",
        "2024-02-30",
        "2024-01-10x",
        "today",
        "+2024-1-10",
        "-2024-1-10",
        " 2024-1-10",
        "2024- 1- 5",
    ];
    for wrong in wrong_dates {
        for filter in [
            dates(&["2024-01-10", wrong]),
            EntryFilter::range(Some(wrong), None),
            EntryFilter::range(None, Some(wrong)),
        ] {
            assert!(get_filtered_entries(&db, &filter).is_err(), "{wrong}");
            assert!(list_entry_days(&db, &filter).is_err(), "{wrong}");
        }
    }
}

#[test]
fn only_a_filter_can_fail_because_nothing_matches() {
    assert_eq!(EntryFilter::default().check_count(0), Ok(()));
    assert_eq!(dates(&["2024-01-10"]).check_count(1), Ok(()));
    let error = tags(&[1]).check_count(0).unwrap_err();
    assert_eq!(error, ERR_NO_ENTRIES_MATCH);
}

#[test]
fn an_unknown_field_is_an_error() {
    let filter: EntryFilter =
        serde_json::from_str(r#"{"dateFrom":"2024-01-01","tagIds":[3]}"#).unwrap();
    assert_eq!(filter.date_from.as_deref(), Some("2024-01-01"));
    assert_eq!(filter.tag_ids, Some(vec![3]));
    assert!(serde_json::from_str::<EntryFilter>(r#"{"tag_ids":[3]}"#).is_err());
}
