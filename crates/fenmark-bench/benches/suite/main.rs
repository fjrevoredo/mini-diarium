//! The benchmarks of Fenmark. Each one is an action that a user waits for, or the cipher.
//!
//! Do not change what a name measures. Give a benchmark with a new meaning a new name, because the
//! results of all releases are compared by name. The list of names is also in
//! `scripts/benchmark-lib.mjs`.

mod adapter;
mod fixtures;

use criterion::{criterion_group, criterion_main, BatchSize, Criterion, Throughput};
use fixtures::{JournalFile, REALISTIC_HTML};
use mini_diarium_core::crypto::cipher::{decrypt, encrypt, Key};
use mini_diarium_core::db::{
    get_all_entry_dates, get_entries_by_date, get_entries_for_timeline, insert_entry,
    open_database, open_database_auto,
};
use mini_diarium_core::search::search_entries;
use std::cell::LazyCell;
use std::time::Duration;

fn crypto(c: &mut Criterion) {
    let key = Key::from_slice(&[42; 32]).unwrap();
    let plaintext = vec![0xAB; 10_240];
    let ciphertext = encrypt(&key, &plaintext).unwrap();
    c.bench_function("crypto/encrypt_10k", |b| {
        b.iter(|| encrypt(&key, &plaintext).unwrap());
    });
    c.bench_function("crypto/decrypt_10k", |b| {
        b.iter(|| decrypt(&key, &ciphertext).unwrap());
    });
}

fn read(c: &mut Criterion) {
    // Criterion calls the closure of a benchmark again for each sample, and never when the
    // benchmark is not selected. So the journal is made outside of it, and only when it is needed.
    let journal = LazyCell::new(fixtures::text_journal);

    c.bench_function("entry/load_day", |b| {
        let (db, day) = (&*journal, fixtures::date(fixtures::ENTRIES / 2));
        b.iter(|| assert_eq!(get_entries_by_date(db, &day).unwrap().len(), 1));
    });
    c.bench_function("calendar/dates", |b| {
        let db = &*journal;
        b.iter(|| assert_eq!(get_all_entry_dates(db).unwrap().len(), fixtures::ENTRIES));
    });
    c.bench_function("timeline/list", |b| {
        let db = &*journal;
        b.iter(|| {
            let rows = get_entries_for_timeline(db).unwrap().len();
            assert_eq!(rows, fixtures::ENTRIES);
        });
    });
    // The search decrypts all entries, because an index would be plaintext on the disk. Above
    // 150 ms for `all_match`, that design must be reviewed.
    for (name, query, matches) in [
        ("search/all_match", "authentication", fixtures::ENTRIES),
        ("search/no_match", "zyxwvut", 0),
    ] {
        c.bench_function(name, |b| {
            let db = &*journal;
            b.iter(|| assert_eq!(search_entries(db, query).unwrap().total_matches, matches));
        });
    }
}

fn save(c: &mut Criterion) {
    let journal = LazyCell::new(|| {
        let db = fixtures::memory_journal();
        let entry = fixtures::entry(fixtures::date(0), String::new());
        let id = insert_entry(&db, &entry).unwrap();
        (db, id)
    });

    c.bench_function("entry/save_text", |b| {
        let (db, id) = &*journal;
        b.iter(|| adapter::save_entry(db, *id, "Bench entry", REALISTIC_HTML));
    });
    let mut number = 0;
    c.bench_function("entry/save_image", |b| {
        let (db, id) = &*journal;
        b.iter_batched(
            || {
                number += 1;
                format!("{REALISTIC_HTML}{}", fixtures::picture_html(number))
            },
            |text| adapter::save_entry(db, *id, "Bench entry", &text),
            BatchSize::LargeInput,
        );
        // Each save replaced the picture of the save before it.
        fixtures::assert_pictures(db, 1);
    });
}

fn unlock(c: &mut Criterion) {
    let with_device_key = LazyCell::new(|| fixtures::closed_journal(false));
    let with_password = LazyCell::new(|| fixtures::closed_journal(true));

    let mut group = c.benchmark_group("journal");
    group.bench_function("open_device_key", |b| {
        let (folder, path) = &*with_device_key;
        let backups = folder.path().join("backups");
        b.iter_batched(
            || (),
            |()| open_database_auto(path, &fixtures::DEVICE_KEY, backups.clone()).unwrap(),
            BatchSize::PerIteration,
        );
    });
    // The key derivation takes more than 100 ms by design.
    group.sample_size(10);
    group.bench_function("unlock_password", |b| {
        let (folder, path) = &*with_password;
        let backups = folder.path().join("backups");
        b.iter_batched(
            || fixtures::PASSWORD.to_string(),
            |password| open_database(path, password, backups.clone()).unwrap(),
            BatchSize::PerIteration,
        );
    });
    group.finish();
}

#[cfg(not(any(feature = "api-v0-7", feature = "api-v0-10")))]
fn export(c: &mut Criterion) {
    // The fields drop in this order, so the journal closes before its folder goes.
    let journal = LazyCell::new(|| {
        let JournalFile { db, folder, .. } = JournalFile::text();
        (adapter::export::JsonExport::new(db), folder)
    });

    let mut group = c.benchmark_group("export");
    group.sample_size(10);
    group.bench_function("json", |b| {
        let (export, folder) = &*journal;
        let file = folder.path().join("export.json");
        b.iter(|| assert_eq!(export.run(&file), fixtures::ENTRIES));
    });
    group.finish();
}

/// The API of these releases has no export that writes in parts.
#[cfg(any(feature = "api-v0-7", feature = "api-v0-10"))]
fn export(_: &mut Criterion) {}

/// Whether the command line runs this benchmark. Criterion needs the size of the journal before it
/// calls the benchmark, so the journal cannot be made inside of it.
fn is_selected(name: &str) -> bool {
    let has = |wanted: &str| std::env::args().any(|argument| argument == wanted);
    !has("--list") && (!has("--exact") || has(name))
}

fn backup(c: &mut Criterion) {
    type MakeJournal = fn() -> JournalFile;
    let journals: [(&str, MakeJournal); 2] = [
        ("text", JournalFile::text),
        ("images", JournalFile::pictures),
    ];

    let mut group = c.benchmark_group("backup");
    group.sample_size(10);
    for (name, make_journal) in journals {
        let journal = LazyCell::new(make_journal);
        if is_selected(&format!("backup/{name}")) {
            group.throughput(Throughput::Bytes(journal.size()));
        }
        group.bench_function(name, |b| {
            let journal = &*journal;
            b.iter_batched(
                || tempfile::tempdir_in(journal.folder.path()).unwrap(),
                |target| {
                    adapter::back_up(&journal.db, &journal.path, target.path());
                    // Criterion drops the result, and so removes the folder, outside the
                    // measured time.
                    target
                },
                BatchSize::PerIteration,
            );
        });
    }
    group.finish();
}

fn settings() -> Criterion {
    Criterion::default()
        .sample_size(20)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2))
}

criterion_group! {
    name = suite;
    config = settings();
    targets = crypto, read, save, unlock, export, backup
}
criterion_main!(suite);
