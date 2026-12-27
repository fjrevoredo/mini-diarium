use super::*;
use std::fs;

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(format!("test_config_{}", name));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn test_load_no_config_returns_none() {
    let dir = temp_dir("no_config");
    // No config.json written
    let result = load_diary_dir(&dir);
    assert!(result.is_none());
    cleanup(&dir);
}

#[test]
fn test_load_empty_diary_dir_returns_none() {
    let dir = temp_dir("empty_dir");
    // Config file exists but diary_dir is null
    fs::write(dir.join(CONFIG_FILE), r#"{"diary_dir": null}"#).unwrap();
    let result = load_diary_dir(&dir);
    assert!(result.is_none());
    cleanup(&dir);
}

#[test]
fn test_save_and_load_roundtrip() {
    let dir = temp_dir("roundtrip");
    // Use a path derived from temp_dir() so it is absolute on all platforms.
    let diary_dir = std::env::temp_dir().join("mini-diarium-test-diary");
    save_diary_dir(&dir, &diary_dir).unwrap();
    let loaded = load_diary_dir(&dir).expect("Should load saved dir");
    assert_eq!(loaded, diary_dir);
    cleanup(&dir);
}

#[test]
fn test_load_invalid_json_returns_none() {
    let dir = temp_dir("invalid_json");
    fs::write(dir.join(CONFIG_FILE), "not valid json {{{{").unwrap();
    let result = load_diary_dir(&dir);
    assert!(result.is_none());
    cleanup(&dir);
}

#[test]
fn test_save_overwrites_existing_diary_dir() {
    let dir = temp_dir("overwrite");
    let base = std::env::temp_dir();
    let first = base.join("mini-diarium-first");
    let second = base.join("mini-diarium-second");
    save_diary_dir(&dir, &first).unwrap();
    save_diary_dir(&dir, &second).unwrap();
    let loaded = load_diary_dir(&dir).expect("Should load updated dir");
    assert_eq!(loaded, second);
    cleanup(&dir);
}

#[test]
fn test_load_relative_path_rejected() {
    let dir = temp_dir("relative_path");
    fs::write(
        dir.join(CONFIG_FILE),
        r#"{"diary_dir": "../../etc/passwd"}"#,
    )
    .unwrap();
    let result = load_diary_dir(&dir);
    assert!(result.is_none(), "relative path should be rejected");
    cleanup(&dir);
}

// ─── Journal tests ───────────────────────────────────────────────────────

#[test]
fn test_load_journals_fresh_install_returns_empty() {
    let dir = temp_dir("journals_fresh");
    let journals = load_journals(&dir);
    assert!(journals.is_empty());
    cleanup(&dir);
}

#[test]
fn test_load_journals_legacy_migration() {
    let dir = temp_dir("journals_legacy");
    let diary_path = std::env::temp_dir().join("mini-diarium-legacy-test");
    fs::write(
        dir.join(CONFIG_FILE),
        format!(
            r#"{{"diary_dir": "{}"}}"#,
            diary_path.to_str().unwrap().replace('\\', "\\\\")
        ),
    )
    .unwrap();

    let journals = load_journals(&dir);
    assert_eq!(journals.len(), 1);
    assert_eq!(journals[0].name, "My Journal");
    assert_eq!(journals[0].path, diary_path.to_str().unwrap());
    assert_eq!(journals[0].id.len(), 16); // 8 bytes → 16 hex chars

    // Calling again should return the persisted list (not re-migrate)
    let journals2 = load_journals(&dir);
    assert_eq!(journals2.len(), 1);
    assert_eq!(journals2[0].id, journals[0].id);

    cleanup(&dir);
}

#[test]
fn test_load_journals_ignores_a_relative_legacy_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.json");
    let legacy = r#"{"diary_dir":"relative/diary"}"#;
    std::fs::write(&file, legacy).unwrap();

    assert!(load_journals(dir.path()).is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy);
}

#[test]
fn test_save_and_load_journals_roundtrip() {
    let dir = temp_dir("journals_roundtrip");
    let journals = vec![
        JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "aabbccdd11223344".to_string(),
            name: "Personal".to_string(),
            path: std::env::temp_dir()
                .join("j1")
                .to_str()
                .unwrap()
                .to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: None,
        },
        JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "eeff00112233aabb".to_string(),
            name: "Work".to_string(),
            path: std::env::temp_dir()
                .join("j2")
                .to_str()
                .unwrap()
                .to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: None,
        },
    ];
    save_journals(&dir, &journals, "aabbccdd11223344").unwrap();

    let loaded = load_journals(&dir);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].name, "Personal");
    assert_eq!(loaded[1].name, "Work");

    let active = load_active_journal_id(&dir);
    assert_eq!(active, Some("aabbccdd11223344".to_string()));

    // diary_dir should be synced to active journal
    let diary_dir = load_diary_dir(&dir).unwrap();
    assert_eq!(diary_dir, std::env::temp_dir().join("j1"));

    cleanup(&dir);
}

#[test]
fn test_save_active_journal_id_syncs_diary_dir() {
    let dir = temp_dir("journals_active_sync");
    let journals = vec![
        JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "aaaa".to_string(),
            name: "A".to_string(),
            path: std::env::temp_dir()
                .join("ja")
                .to_str()
                .unwrap()
                .to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: None,
        },
        JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "bbbb".to_string(),
            name: "B".to_string(),
            path: std::env::temp_dir()
                .join("jb")
                .to_str()
                .unwrap()
                .to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: None,
        },
    ];
    save_journals(&dir, &journals, "aaaa").unwrap();

    // Switch active to B
    save_active_journal_id(&dir, "bbbb").unwrap();
    let diary_dir = load_diary_dir(&dir).unwrap();
    assert_eq!(diary_dir, std::env::temp_dir().join("jb"));

    cleanup(&dir);
}

#[test]
fn test_generate_journal_id_format() {
    let id = generate_journal_id();
    assert_eq!(id.len(), 16);
    assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn test_save_journal_auto_key_roundtrip() {
    let dir = temp_dir("auto_key_roundtrip");
    let journals = vec![JournalConfig {
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        id: "testid1234567890".to_string(),
        name: "Auto Journal".to_string(),
        path: std::env::temp_dir()
            .join("aj")
            .to_str()
            .unwrap()
            .to_string(),
        auto_key: None,
        db_filename: None,
        require_all_auth: None,
    }];
    save_journals(&dir, &journals, "testid1234567890").unwrap();

    save_journal_auto_key(&dir, "testid1234567890", Some("deadbeef")).unwrap();
    let loaded = load_journals(&dir);
    assert_eq!(loaded[0].auto_key.as_deref(), Some("deadbeef"));

    cleanup(&dir);
}

#[test]
fn test_set_journal_require_all_auth_roundtrip() {
    let dir = temp_dir("require_all_auth_rt");
    let journals = vec![JournalConfig {
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        id: "testid1234567890".to_string(),
        name: "Test Journal".to_string(),
        path: std::env::temp_dir()
            .join("raj")
            .to_str()
            .unwrap()
            .to_string(),
        auto_key: None,
        db_filename: None,
        require_all_auth: None,
    }];
    save_journals(&dir, &journals, "testid1234567890").unwrap();

    // Enable require_all_auth
    set_journal_require_all_auth(&dir, "testid1234567890", true).unwrap();
    let loaded = load_journals(&dir);
    assert_eq!(loaded[0].require_all_auth, Some(true));

    // Disable (clears to None, which omits from JSON)
    set_journal_require_all_auth(&dir, "testid1234567890", false).unwrap();
    let loaded2 = load_journals(&dir);
    assert!(loaded2[0].require_all_auth.is_none());

    cleanup(&dir);
}

#[test]
fn test_save_journal_auto_key_clear() {
    let dir = temp_dir("auto_key_clear");
    let journals = vec![JournalConfig {
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        id: "testid1234567890".to_string(),
        name: "Auto Journal".to_string(),
        path: std::env::temp_dir()
            .join("aj2")
            .to_str()
            .unwrap()
            .to_string(),
        auto_key: Some("deadbeef".to_string()),
        db_filename: None,
        require_all_auth: None,
    }];
    save_journals(&dir, &journals, "testid1234567890").unwrap();

    save_journal_auto_key(&dir, "testid1234567890", None).unwrap();
    let loaded = load_journals(&dir);
    assert!(loaded[0].auto_key.is_none());

    cleanup(&dir);
}

#[test]
fn test_default_journal_dir_prefers_documents() {
    let app_data = PathBuf::from("/app-data");
    let documents = PathBuf::from("/home/jon/Documents");

    let dir = default_journal_dir(&app_data, Some(&documents), |_| false);

    assert_eq!(dir, documents.join("Fenmark"));
}

#[test]
fn test_default_journal_dir_keeps_existing_legacy_folder() {
    let app_data = PathBuf::from("/app-data");
    let documents = PathBuf::from("/home/jon/Documents");
    let legacy = documents.join("Mini Diarium");

    let dir = default_journal_dir(&app_data, Some(&documents), |p| p == legacy.as_path());

    assert_eq!(dir, legacy);
}

#[test]
fn test_default_journal_dir_ignores_legacy_folder_name_when_it_is_absent() {
    let app_data = PathBuf::from("/app-data");
    let documents = PathBuf::from("/home/jon/Documents");
    // Only an unrelated folder exists: the new name wins.
    let other = documents.join("Something Else");

    let dir = default_journal_dir(&app_data, Some(&documents), |p| p == other.as_path());

    assert_eq!(dir, documents.join("Fenmark"));
}

#[test]
fn test_default_journal_dir_falls_back_to_app_data() {
    let app_data = PathBuf::from("/app-data");

    let dir = default_journal_dir(&app_data, None, |_| true);

    assert_eq!(dir, app_data.join("journals"));
}

#[test]
fn test_db_filename_accepts_ordinary_names_on_every_platform() {
    for windows_rules in [false, true] {
        assert!(is_valid_db_filename(
            "diary.db",
            windows_rules,
            FilenameCheck::Register
        ));
        assert!(is_valid_db_filename(
            "Jon's Journal (2026).db",
            windows_rules,
            FilenameCheck::Register
        ));
        // Only whole stems are device names; a name that merely starts with one is fine.
        assert!(is_valid_db_filename(
            "Console.db",
            windows_rules,
            FilenameCheck::Register
        ));
        assert!(is_valid_db_filename(
            "COM10.db",
            windows_rules,
            FilenameCheck::Register
        ));
    }
    assert!(validate_db_filename("diary.db").is_ok());
}

/// The three names the old sanitizer rewrote: each must now pass unchanged.
#[test]
fn test_db_filename_accepts_names_the_old_sanitizer_rewrote() {
    let long = format!("{}.db", "a".repeat(65));
    for windows_rules in [false, true] {
        assert!(is_valid_db_filename(
            &long,
            windows_rules,
            FilenameCheck::Register
        ));
        assert!(is_valid_db_filename(
            "work  notes.db",
            windows_rules,
            FilenameCheck::Register
        ));
    }
    // `:` is legal on Linux and macOS, and reserved on Windows.
    assert!(is_valid_db_filename(
        "work:notes.db",
        false,
        FilenameCheck::Register
    ));
    assert!(!is_valid_db_filename(
        "work:notes.db",
        true,
        FilenameCheck::Register
    ));
}

/// The load-bearing case: a separator would escape the folder the caller chose.
#[test]
fn test_db_filename_rejects_separators_and_control_characters_everywhere() {
    for windows_rules in [false, true] {
        for name in [
            "../../etc/passwd.db",
            "sub/diary.db",
            "we\u{0}ird.db",
            "line\nbreak.db",
            "",
            ".",
            "..",
        ] {
            assert!(
                !is_valid_db_filename(name, windows_rules, FilenameCheck::Register),
                "accepted {name:?}"
            );
        }
    }
    // A backslash is a separator on Windows, and a config.json can move between platforms, so
    // it is refused everywhere. On Linux and macOS the picker keeps it in the filename, and the
    // user gets this refusal instead of a different file.
    for windows_rules in [false, true] {
        assert!(!is_valid_db_filename(
            "C:\\Users\\jon.db",
            windows_rules,
            FilenameCheck::Register
        ));
        assert!(!is_valid_db_filename(
            "back\\slash.db",
            windows_rules,
            FilenameCheck::Register
        ));
        assert!(!is_valid_db_filename(
            "..\\outside.db",
            windows_rules,
            FilenameCheck::Register
        ));
    }
}

/// A saved filename is joined only after this host's rules accept it.
#[test]
fn test_journal_db_paths_refuses_a_name_that_leaves_the_folder() {
    let dir = PathBuf::from("journal-dir");
    let mut names = vec!["..\\outside.db", "..", "sub/outside.db", ""];
    if cfg!(windows) {
        names.extend(["C:outside.db", "diary.db:stream"]);
    }

    for name in names {
        assert_eq!(
            journal_db_paths(&dir, Some(name)).unwrap_err(),
            "Invalid journal filename",
            "accepted {name:?}"
        );
    }
}

#[test]
fn test_journal_db_paths_joins_a_valid_name_unchanged() {
    let dir = PathBuf::from("journal-dir");

    assert_eq!(
        journal_db_paths(&dir, None).unwrap(),
        (dir.join("diary.db"), dir.join("backups").join("diary"))
    );
    assert_eq!(
        journal_db_paths(&dir, Some("Work  Notes.DB")).unwrap(),
        (
            dir.join("Work  Notes.DB"),
            dir.join("backups").join("Work  Notes")
        )
    );
}

#[test]
fn test_db_filename_rejects_windows_reserved_names_only_on_windows() {
    for name in [
        "CON",
        "nul.db",
        "COM9.db",
        "LPT1.notes.db",
        "a?.db",
        "a*.db",
        "a|b.db",
    ] {
        assert!(
            !is_valid_db_filename(name, true, FilenameCheck::Register),
            "accepted {name:?}"
        );
        assert!(
            is_valid_db_filename(name, false, FilenameCheck::Register),
            "refused {name:?}"
        );
    }
}

#[test]
fn test_db_filename_rejects_trailing_dots_and_spaces_on_windows() {
    // Windows drops these silently, so "Work." and "Work" would resolve to one file.
    for name in ["Work.", "Work...", "Work "] {
        assert!(
            !is_valid_db_filename(name, true, FilenameCheck::Register),
            "accepted {name:?}"
        );
        assert!(
            is_valid_db_filename(name, false, FilenameCheck::Register),
            "refused {name:?}"
        );
    }
}

/// Names exactly `len` UTF-8 bytes long, one ASCII and one made of 2-byte characters.
fn names_of_byte_length(len: usize) -> [String; 2] {
    let ascii = format!("{}.db", "a".repeat(len - 3));
    // 'é' is 2 bytes; the ".db" suffix is 3, so pad an odd remainder with one ASCII letter.
    let wide_len = len - 3;
    let wide = format!(
        "{}{}.db",
        "é".repeat(wide_len / 2),
        "a".repeat(wide_len % 2)
    );
    [ascii, wide]
}

#[test]
fn test_db_filename_caps_the_length_in_bytes() {
    for windows_rules in [false, true] {
        for name in names_of_byte_length(MAX_DB_FILENAME_BYTES) {
            assert_eq!(name.len(), MAX_DB_FILENAME_BYTES);
            assert!(
                is_valid_db_filename(&name, windows_rules, FilenameCheck::Register),
                "refused {name:?}"
            );
        }
        for name in names_of_byte_length(MAX_DB_FILENAME_BYTES + 1) {
            assert!(
                !is_valid_db_filename(&name, windows_rules, FilenameCheck::Register),
                "accepted {name:?}"
            );
        }
    }
}

/// A journal registered by an older version with a name longer than today's registration cap
/// must keep working: the saved name is checked against the looser use-time cap.
#[test]
fn test_journal_db_paths_accepts_a_saved_name_up_to_the_use_time_cap() {
    let dir = PathBuf::from("journal-dir");

    for name in names_of_byte_length(MAX_DB_FILENAME_BYTES_IN_USE) {
        assert_eq!(name.len(), MAX_DB_FILENAME_BYTES_IN_USE);
        assert_eq!(
            journal_db_paths(&dir, Some(&name)).unwrap().0,
            dir.join(&name)
        );
        for windows_rules in [false, true] {
            assert!(
                is_valid_db_filename(&name, windows_rules, FilenameCheck::Use),
                "refused {name:?}"
            );
        }
    }
    for name in names_of_byte_length(MAX_DB_FILENAME_BYTES_IN_USE + 1) {
        assert_eq!(
            journal_db_paths(&dir, Some(&name)).unwrap_err(),
            "Invalid journal filename"
        );
        for windows_rules in [false, true] {
            assert!(
                !is_valid_db_filename(&name, windows_rules, FilenameCheck::Use),
                "accepted {name:?}"
            );
        }
    }
}

#[test]
fn test_registration_still_refuses_names_over_200_bytes() {
    for len in [MAX_DB_FILENAME_BYTES + 1, MAX_DB_FILENAME_BYTES_IN_USE] {
        for name in names_of_byte_length(len) {
            assert_eq!(
                validate_db_filename(&name).unwrap_err(),
                "Invalid journal filename",
                "registered {len} bytes"
            );
        }
    }
}

/// The caps must leave room for the files SQLite and the app create next to the database: a
/// name at either limit has to survive creation and a write, which needs the `-journal` file,
/// and the longest sibling (the restore stage's own rollback journal) must fit too.
#[test]
fn test_a_database_at_the_filename_limit_can_be_created_and_written() {
    use crate::db::{create_database_auto, insert_entry, DiaryEntry};

    let tmp = tempfile::tempdir().unwrap();
    // On Windows this yields a `\\?\` path, so the test measures the per-name limit, not the
    // separate 260-character total path limit.
    let dir = tmp.path().canonicalize().unwrap();

    let registered = names_of_byte_length(MAX_DB_FILENAME_BYTES);
    let in_use = names_of_byte_length(MAX_DB_FILENAME_BYTES_IN_USE);
    for name in registered.iter().chain(in_use.iter()) {
        let (db_path, _) = journal_db_paths(&dir, Some(name)).unwrap();

        let db = create_database_auto(&db_path, &[7u8; 32])
            .unwrap_or_else(|e| panic!("could not create {name:?}: {e}"));
        let entry = DiaryEntry {
            id: 0,
            date: "2026-10-10".to_string(),
            title: "Limit".to_string(),
            text: "body".to_string(),
            word_count: 1,
            date_created: "2026-10-10T00:00:00Z".to_string(),
            date_updated: "2026-10-10T00:00:00Z".to_string(),
            metadata: None,
            locked: false,
        };
        insert_entry(&db, &entry).unwrap_or_else(|e| panic!("could not write {name:?}: {e}"));
        drop(db);

        // The longest sibling name: SQLite's rollback journal of the restore stage.
        let staged = dir.join(format!("{name}.restoring.tmp-journal"));
        std::fs::write(&staged, b"x")
            .unwrap_or_else(|e| panic!("could not create the sibling of {name:?}: {e}"));
        std::fs::remove_file(&staged).unwrap();
    }
}

#[test]
fn test_db_filename_error_is_not_in_the_filesystem_bucket() {
    let err = validate_db_filename("a/b.db").unwrap_err();

    assert_eq!(err, "Invalid journal filename");
    // mapTauriError maps "Failed to …" to a permissions message, which would be wrong here.
    assert!(!err.starts_with("Failed to"));
}

/// The fail-closed reader behind key-file password replacement: only a readable config that
/// lists exactly one journal with this database path, with its legacy flag unset or false,
/// reads as `Ok(false)`.
#[test]
fn test_load_legacy_require_all_auth_for_db_path_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("diary.db");
    let journal = |id: &str, filename: Option<&str>, flag: Option<bool>| JournalConfig {
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        id: id.to_string(),
        name: "Journal".to_string(),
        path: dir.path().to_str().unwrap().to_string(),
        auto_key: None,
        db_filename: filename.map(str::to_string),
        require_all_auth: flag,
    };
    let read = || load_legacy_require_all_auth_for_db_path(dir.path(), &db_path);

    // No config.json at all.
    assert!(read().is_err());

    // Unparseable config.json.
    fs::write(dir.path().join(CONFIG_FILE), "{ not json").unwrap();
    assert!(read().is_err());

    // Readable, but no journal has this database path.
    fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"journals": [], "active_journal_id": "j1"}"#,
    )
    .unwrap();
    assert!(read().is_err());
    save_journals(dir.path(), &[journal("j2", Some("other.db"), None)], "j2").unwrap();
    assert!(read().is_err());

    save_journals(dir.path(), &[journal("j1", None, None)], "j1").unwrap();
    assert_eq!(read(), Ok(false));

    save_journals(
        dir.path(),
        &[journal("j1", Some("diary.db"), Some(false))],
        "j1",
    )
    .unwrap();
    assert_eq!(read(), Ok(false));

    save_journals(dir.path(), &[journal("j1", None, Some(true))], "j1").unwrap();
    assert_eq!(read(), Ok(true));

    // The active id names another journal: the flag still comes from this database's journal.
    save_journals(
        dir.path(),
        &[
            journal("j1", None, Some(true)),
            journal("j2", Some("other.db"), Some(false)),
        ],
        "j2",
    )
    .unwrap();
    assert_eq!(read(), Ok(true));
    save_journals(
        dir.path(),
        &[
            journal("j1", None, Some(false)),
            journal("j2", Some("other.db"), Some(true)),
        ],
        "j2",
    )
    .unwrap();
    assert_eq!(read(), Ok(false));

    // Two entries for one database path are ambiguous and refuse.
    save_journals(
        dir.path(),
        &[
            journal("j1", None, Some(false)),
            journal("j3", None, Some(false)),
        ],
        "j1",
    )
    .unwrap();
    assert!(read().is_err());
}

fn backup_journal(dir: &Path, file: &str) -> JournalConfig {
    JournalConfig {
        id: file.into(),
        name: file.into(),
        path: dir.to_string_lossy().into_owned(),
        auto_key: None,
        db_filename: Some(file.into()),
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        require_all_auth: None,
    }
}

#[test]
fn test_existing_collision_is_repaired_once() {
    let dir = tempfile::tempdir().unwrap();
    let journals = ["work", "work.db", "WORK.DB"].map(|file| backup_journal(dir.path(), file));
    save_journals(dir.path(), &journals, "work.db").unwrap();
    repair_backup_folders(dir.path()).unwrap();
    let first = std::fs::read(dir.path().join(CONFIG_FILE)).unwrap();
    let saved = strict_journals(dir.path()).unwrap();
    assert_eq!(saved[0].backups_folder, None);
    assert_eq!(saved[1].backups_folder.as_deref(), Some("work.db.backups"));
    assert_eq!(
        saved[2].backups_folder.as_deref(),
        Some("WORK.DB-2.backups")
    );
    repair_backup_folders(dir.path()).unwrap();
    assert_eq!(std::fs::read(dir.path().join(CONFIG_FILE)).unwrap(), first);
}

#[test]
fn test_readded_journal_finds_its_backups_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = backup_journal(dir.path(), "work.db");
    std::fs::create_dir_all(dir.path().join("backups/work.db.backups")).unwrap();
    assign_backup_folder(&mut j, &[], true).unwrap();
    assert_eq!(j.backups_folder.as_deref(), Some("work.db.backups"));
}

#[test]
fn test_invalid_saved_backups_folder_is_refused() {
    let mut j = backup_journal(Path::new("."), "work.db");
    for name in ["..", "../escape", "a/b", ""] {
        j.backups_folder = Some(name.into());
        assert!(registered_paths(&j).is_err());
    }
    for n in [200, 233] {
        let file = "a".repeat(n);
        j.db_filename = Some(file.clone());
        j.backups_folder = Some(format!("{file}.backups"));
        assert!(registered_paths(&j).is_ok());
    }
}

#[test]
fn test_move_into_folder_with_same_stem_gets_own_backups_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut moving = backup_journal(dir.path(), "work.db");
    assign_backup_folder(&mut moving, &[backup_journal(dir.path(), "work")], false).unwrap();
    assert_eq!(
        registered_paths(&moving).unwrap().1,
        dir.path().join("backups/work.db.backups")
    );
}

#[test]
fn switch_defaults_on_and_refuses_unknown_or_malformed_config() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let j = backup_journal(dir, "work");
    save_journals(dir, &[j], "work").unwrap();
    assert!(user_backups_enabled(dir, Some("work")));
    assert!(set_user_backups_enabled(dir, "unknown", false).is_err());
    set_user_backups_enabled(dir, "work", false).unwrap();
    assert!(!user_backups_enabled(dir, Some("work")));
    std::fs::write(dir.join(CONFIG_FILE), "{").unwrap();
    assert!(user_backups_enabled(dir, Some("work")));
    assert!(set_user_backups_enabled(dir, "work", false).is_err());
    assert_eq!(std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap(), "{");
}

// ─── User-selected backup folder ─────────────────────────────────────────────

#[test]
fn config_without_folder_uses_default_store() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save_journals(dir, &[backup_journal(dir, "work")], "work").unwrap();
    let text = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
    assert!(!text.contains("user_backups_dir"));
    let saved = strict_journals(dir).unwrap();
    assert!(external_store(dir, &saved[0]).is_none());
    assert_eq!(
        registered_paths(&saved[0]).unwrap().1,
        dir.join("backups/work")
    );
}

#[test]
fn folder_setting_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save_journals(dir, &[backup_journal(dir, "work")], "work").unwrap();
    let chosen = dir.join("chosen");
    set_user_backups_dir(dir, "work", Some(&chosen)).unwrap();
    let saved = strict_journals(dir).unwrap();
    assert_eq!(saved[0].user_backups_dir.as_deref(), chosen.to_str());
    set_user_backups_dir(dir, "work", None).unwrap();
    assert!(strict_journals(dir).unwrap()[0].user_backups_dir.is_none());
    assert!(set_user_backups_dir(dir, "work", Some(Path::new("relative"))).is_err());
}

#[test]
fn strict_setter_refuses_damaged_config() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save_journals(dir, &[backup_journal(dir, "work")], "work").unwrap();
    assert!(set_user_backups_dir(dir, "unknown", Some(dir)).is_err());
    std::fs::write(dir.join(CONFIG_FILE), "{").unwrap();
    assert!(set_user_backups_dir(dir, "work", Some(dir)).is_err());
    assert_eq!(std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap(), "{");
}

#[test]
fn registered_paths_returns_external_store() {
    // The two locations have two types: `registered_paths` keeps the default store, and
    // `external_store` is the only source of a selected folder.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut j = backup_journal(dir, "work");
    j.user_backups_dir = Some(dir.join("chosen").to_string_lossy().into_owned());
    let store = external_store(dir, &j).unwrap();
    assert_eq!(store.dir(), dir.join("chosen/fenmark-work"));
    assert_eq!(registered_paths(&j).unwrap().1, dir.join("backups/work"));

    // A folder from another operating system falls back to the default store.
    j.user_backups_dir = Some("not absolute".into());
    assert!(external_store(dir, &j).is_none());
}

#[test]
fn repair_does_not_change_external_journal() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut external = backup_journal(dir, "work");
    let chosen = dir.join("chosen").to_string_lossy().into_owned();
    external.user_backups_dir = Some(chosen.clone());
    let sibling = backup_journal(dir, "work.db");
    save_journals(dir, &[external, sibling], "work").unwrap();
    repair_backup_folders(dir).unwrap();
    let saved = strict_journals(dir).unwrap();
    assert_eq!(saved[0].user_backups_dir, Some(chosen));
    assert_eq!(saved[0].backups_folder, None);
    // The default folder of the external journal stays reserved for its return.
    assert_eq!(saved[1].backups_folder.as_deref(), Some("work.db.backups"));
}

#[test]
fn return_to_default_avoids_sibling_collision() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut external = backup_journal(dir, "work.db");
    external.user_backups_dir = Some(dir.join("chosen").to_string_lossy().into_owned());
    save_journals(dir, &[external, backup_journal(dir, "work")], "work").unwrap();
    let planned = default_store_on_return(dir, "work.db").unwrap();
    set_user_backups_dir(dir, "work.db", None).unwrap();
    let saved = strict_journals(dir).unwrap();
    let store = registered_paths(&saved[0]).unwrap().1;
    assert_eq!(store, planned);
    assert_eq!(store, dir.join("backups/work.db.backups"));
}

// ─── Atomic save_config tests (TODO-0182) ────────────────────────────────────

fn dir_entry_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != CONFIG_LOCK_FILE)
        .collect();
    names.sort();
    names
}

fn local_only_journal(dir: &Path, id: &str, name: &str, key_hex: &str) -> JournalConfig {
    JournalConfig {
        id: id.to_string(),
        name: name.to_string(),
        path: dir.to_string_lossy().into_owned(),
        auto_key: Some(key_hex.to_string()),
        db_filename: None,
        backups_folder: None,
        user_backups_dir: None,
        user_backups_enabled: None,
        require_all_auth: None,
    }
}

#[test]
fn test_save_config_first_creation_is_private_and_leaves_no_temp_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key = "11".repeat(32);
    let journal = local_only_journal(dir, "j1", "Local", &key);

    save_journals(dir, &[journal], "j1").unwrap();

    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
    let loaded = load_journals(dir);
    assert_eq!(loaded.len(), 1);
    assert!(loaded[0].auto_key.as_deref() == Some(key.as_str()));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.join(CONFIG_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "config.json must be created with mode 0600");
    }

    #[cfg(windows)]
    {
        let sid = win_atomic::current_user_sid_string().unwrap();
        let dacl = win_atomic::read_dacl_sddl(&dir.join(CONFIG_FILE)).unwrap();
        assert!(
            dacl.starts_with("D:P") && dacl.contains(&sid),
            "expected protected current-user DACL, got {dacl}"
        );
    }
}

#[test]
fn test_save_config_update_preserves_private_permissions_and_replaces_content() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key1 = "22".repeat(32);
    let key2 = "33".repeat(32);

    save_journals(dir, &[local_only_journal(dir, "j1", "First", &key1)], "j1").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Even if an older install created config.json with 0644, updating must not keep it weak.
        fs::set_permissions(dir.join(CONFIG_FILE), fs::Permissions::from_mode(0o644)).unwrap();
    }

    #[cfg(windows)]
    let expected_dacl = {
        let sid = win_atomic::current_user_sid_string().unwrap();
        let custom = format!("D:P(A;;FA;;;{sid})");
        win_atomic::set_dacl_sddl(&dir.join(CONFIG_FILE), &custom).unwrap();
        win_atomic::read_dacl_sddl(&dir.join(CONFIG_FILE)).unwrap()
    };

    save_journals(dir, &[local_only_journal(dir, "j1", "Second", &key2)], "j1").unwrap();

    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
    let loaded = load_journals(dir);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, "Second");
    assert!(loaded[0].auto_key.as_deref() == Some(key2.as_str()));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.join(CONFIG_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "config.json update must enforce mode 0600");
    }

    #[cfg(windows)]
    {
        let actual_dacl = win_atomic::read_dacl_sddl(&dir.join(CONFIG_FILE)).unwrap();
        assert_eq!(
            actual_dacl, expected_dacl,
            "Windows ReplaceFileW must preserve the existing restrictive DACL"
        );
    }
}

#[test]
fn test_save_config_rejects_readonly_directory_and_symlink_destinations() {
    // 1. Read-only destination (Unix 0400 / Windows FILE_ATTRIBUTE_READONLY)
    {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let key = "44".repeat(32);
        save_journals(dir, &[local_only_journal(dir, "j1", "RO", &key)], "j1").unwrap();
        let config_path = dir.join(CONFIG_FILE);
        let original = fs::read(&config_path).unwrap();

        let mut perms = fs::metadata(&config_path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&config_path, perms).unwrap();

        let err = save_journals(
            dir,
            &[local_only_journal(dir, "j1", "Mutated", &"55".repeat(32))],
            "j1",
        )
        .unwrap_err();
        assert!(err.contains("read-only"), "unexpected error: {err}");
        assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
        assert!(fs::read(&config_path).unwrap() == original);

        // Restore writability so tempdir cleanup succeeds on all platforms.
        let mut perms = fs::metadata(&config_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(&config_path, perms).unwrap();
    }

    // 2. Directory occupying config.json
    {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir(dir.join(CONFIG_FILE)).unwrap();
        let err = save_journals(
            dir,
            &[local_only_journal(dir, "j1", "Dir", &"66".repeat(32))],
            "j1",
        )
        .unwrap_err();
        assert!(
            err.contains("not a regular file"),
            "unexpected error: {err}"
        );
        assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
    }

    // 3. Symlink at config.json
    {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let target = tmp.path().join("target.json");
        fs::write(&target, b"{\"keep\":true}").unwrap();
        let link = dir.join(CONFIG_FILE);

        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&target, &link).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&target, &link).is_ok();
        #[cfg(not(any(unix, windows)))]
        let linked = false;

        if linked {
            let err = save_journals(
                dir,
                &[local_only_journal(dir, "j1", "Sym", &"77".repeat(32))],
                "j1",
            )
            .unwrap_err();
            assert!(err.contains("symlink"), "unexpected error: {err}");
            assert_eq!(fs::read(&target).unwrap(), b"{\"keep\":true}");
            assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE, "target.json"]);
        }
    }
}

#[test]
fn test_save_config_write_and_sync_failures_preserve_existing_keys_and_clean_temp_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key = "88".repeat(32);
    save_journals(dir, &[local_only_journal(dir, "j1", "Intact", &key)], "j1").unwrap();
    let config_path = dir.join(CONFIG_FILE);
    let original = fs::read(&config_path).unwrap();

    // Simulated partial write failure
    let err = write_config_atomic_with(
        dir,
        b"{\"new\":true}",
        |file, _| {
            file.write_all(b"{\"partial\":").unwrap();
            Err("simulated write failure".to_string())
        },
        replace_config_file,
    )
    .unwrap_err();
    assert_eq!(err, "simulated write failure");
    assert!(fs::read(&config_path).unwrap() == original);
    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);

    // Simulated sync failure after writing all bytes
    let err = write_config_atomic_with(
        dir,
        b"{\"new\":true}",
        |file, bytes| {
            file.write_all(bytes).unwrap();
            Err("simulated sync failure".to_string())
        },
        replace_config_file,
    )
    .unwrap_err();
    assert_eq!(err, "simulated sync failure");
    assert!(fs::read(&config_path).unwrap() == original);
    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
}

#[test]
fn test_save_config_replace_failure_preserves_existing_keys_and_cleans_temp_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key = "99".repeat(32);
    save_journals(dir, &[local_only_journal(dir, "j1", "Intact", &key)], "j1").unwrap();
    let config_path = dir.join(CONFIG_FILE);
    let original = fs::read(&config_path).unwrap();

    // Injected replace failure
    let err = write_config_atomic_with(
        dir,
        b"{\"new\":true}",
        write_and_sync_file,
        |_temp, _dest, existed| {
            assert!(existed);
            Err("simulated replace failure".to_string())
        },
    )
    .unwrap_err();
    assert_eq!(err, "simulated replace failure");
    assert!(fs::read(&config_path).unwrap() == original);
    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);

    // Windows real-FS replace failure: open handle without FILE_SHARE_DELETE
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&config_path)
            .unwrap();

        let err = save_journals(
            dir,
            &[local_only_journal(dir, "j1", "Blocked", &"aa".repeat(32))],
            "j1",
        )
        .unwrap_err();
        assert!(err.contains("Failed to replace config"), "got: {err}");
        assert!(fs::read(&config_path).unwrap() == original);
        assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
    }

    // Windows real-FS restrictive-DACL failure: deny write access (FW) on destination so
    // ReplaceFileW(..., 0, ...) fails without modifying the file or leaving temp files.
    #[cfg(windows)]
    {
        let sid = win_atomic::current_user_sid_string().unwrap();
        let original_dacl = win_atomic::read_dacl_sddl(&config_path).unwrap();
        // Grant read-only access (FR) and deny write (FW) via DACL (without FILE_ATTRIBUTE_READONLY,
        // so this exercises both strict-read fail-closed behavior and ReplaceFileW's ACL enforcement).
        // The file owner retains implicit WRITE_DAC to restore the original DACL afterwards.
        let restricted = format!("D:P(D;;FW;;;{sid})(A;;FR;;;{sid})");
        win_atomic::set_dacl_sddl(&config_path, &restricted).unwrap();

        let save_err = save_journals(
            dir,
            &[local_only_journal(dir, "j1", "AclFail", &"bb".repeat(32))],
            "j1",
        )
        .unwrap_err();
        let replace_err = write_config_atomic_with(
            dir,
            b"{\"journals\":[{\"id\":\"j1\",\"name\":\"AclFail\"}]}",
            write_and_sync_file,
            replace_config_file,
        )
        .unwrap_err();

        // Restore original DACL before assertions so cleanup always succeeds.
        win_atomic::set_dacl_sddl(&config_path, &original_dacl).unwrap();

        assert!(
            save_err.contains("Could not read") || save_err.contains("Failed to replace config"),
            "got: {save_err}"
        );
        assert!(
            replace_err.contains("Failed to replace config"),
            "got: {replace_err}"
        );
        assert!(fs::read(&config_path).unwrap() == original);
        assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
    }
}

#[test]
fn test_save_config_first_creation_failure_leaves_no_destination_or_temp_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();

    let err = write_config_atomic_with(
        dir,
        b"{\"first\":true}",
        |file, _| {
            file.write_all(b"partial").unwrap();
            Err("write failed".to_string())
        },
        replace_config_file,
    )
    .unwrap_err();
    assert_eq!(err, "write failed");
    assert!(dir_entry_names(dir).is_empty());

    let err = write_config_atomic_with(
        dir,
        b"{\"first\":true}",
        write_and_sync_file,
        |_temp, _dest, existed| {
            assert!(!existed);
            Err("replace failed".to_string())
        },
    )
    .unwrap_err();
    assert_eq!(err, "replace failed");
    assert!(dir_entry_names(dir).is_empty());

    // Missing parent directory fails cleanly on temp-file creation.
    let missing_dir = dir.join("does-not-exist");
    let err = save_journals(
        &missing_dir,
        &[local_only_journal(
            &missing_dir,
            "j1",
            "Missing",
            &"cc".repeat(32),
        )],
        "j1",
    )
    .unwrap_err();
    assert!(
        err.contains("Failed to create temporary config file"),
        "got: {err}"
    );
}

#[cfg(windows)]
#[test]
fn test_windows_replace_file_recovers_from_partial_failure_1176_and_1177() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let dest = dir.join(CONFIG_FILE);
    let original = b"{\"journals\":[{\"id\":\"j1\",\"auto_key\":\"original\"}]}";
    let replacement = b"{\"journals\":[{\"id\":\"j1\",\"auto_key\":\"updated\"}]}";

    // Simulate ReplaceFileW error 1176 (ERROR_UNABLE_TO_MOVE_REPLACEMENT):
    // with a backup path, both original `dest` and `temp` remain at their original paths.
    fs::write(&dest, original).unwrap();
    let temp = dir.join(".config.json.temp1176.tmp");
    let backup = dir.join(".config.json.bak1176.bak");
    fs::write(&temp, replacement).unwrap();

    let err = win_atomic::replace_file_with(
        &temp,
        &dest,
        &backup,
        true,
        |_d, _t, _b| Err(std::io::Error::from_raw_os_error(1176)),
        |b, d| fs::rename(b, d),
    )
    .unwrap_err();
    assert_eq!(err.raw_os_error(), Some(1176));
    assert_eq!(fs::read(&dest).unwrap(), original);
    assert!(temp.exists());
    assert!(!backup.exists());
    fs::remove_file(&temp).unwrap();

    // Simulate ReplaceFileW error 1177 (ERROR_UNABLE_TO_MOVE_REPLACEMENT_2):
    // original `dest` was moved to `backup` and replacement remained at `temp` (`dest` missing).
    let temp2 = dir.join(".config.json.temp1177.tmp");
    let backup2 = dir.join(".config.json.bak1177.bak");
    fs::write(&temp2, replacement).unwrap();

    let err = win_atomic::replace_file_with(
        &temp2,
        &dest,
        &backup2,
        true,
        |d, _t, b| {
            fs::rename(d, b).unwrap();
            Err(std::io::Error::from_raw_os_error(1177))
        },
        |b, d| fs::rename(b, d),
    )
    .unwrap_err();
    assert_eq!(err.raw_os_error(), Some(1177));
    assert_eq!(fs::read(&dest).unwrap(), original);
    assert!(!backup2.exists(), "backup must be restored back to dest");
    fs::remove_file(&temp2).unwrap();
    assert_eq!(dir_entry_names(dir), vec![CONFIG_FILE]);
}

#[test]
fn test_malformed_and_missing_config_never_overwritten_by_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let cfg_path = dir.join(CONFIG_FILE);

    // RequireExisting writers fail when config.json does not exist and create nothing.
    assert!(save_active_journal_id(dir, "j1").is_err());
    assert!(save_journal_auto_key(dir, "j1", Some(&"aa".repeat(32))).is_err());
    assert!(set_journal_require_all_auth(dir, "j1", true).is_err());
    assert!(rename_journal(dir, "j1", "New".into()).is_err());
    assert!(set_user_backups_enabled(dir, "j1", false).is_err());
    assert!(!cfg_path.exists());

    // Malformed config.json is never overwritten by any writer (including CreateDefault writers).
    let broken = b"{ \"journals\": [ broken";
    fs::write(&cfg_path, broken).unwrap();
    assert!(save_active_journal_id(dir, "j1").is_err());
    assert!(save_journal_auto_key(dir, "j1", Some(&"aa".repeat(32))).is_err());
    assert!(set_journal_require_all_auth(dir, "j1", false).is_err());
    assert!(rename_journal(dir, "j1", "New".into()).is_err());
    assert!(set_user_backups_enabled(dir, "j1", false).is_err());
    assert!(save_journals(
        dir,
        &[local_only_journal(dir, "j1", "A", &"aa".repeat(32))],
        "j1"
    )
    .is_err());
    assert!(save_diary_dir(dir, dir).is_err());
    assert_eq!(fs::read(&cfg_path).unwrap(), broken);
}

#[test]
fn test_missing_ambiguous_ids_and_mismatched_path_rejected_without_mutation() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key = "ab".repeat(32);
    let j1 = local_only_journal(dir, "j1", "One", &key);
    save_journals(dir, std::slice::from_ref(&j1), "j1").unwrap();
    let before = fs::read(dir.join(CONFIG_FILE)).unwrap();

    // Missing ID rejected everywhere.
    assert!(save_active_journal_id(dir, "missing").is_err());
    assert!(save_journal_auto_key(dir, "missing", None).is_err());
    assert!(set_journal_require_all_auth(dir, "missing", true).is_err());
    assert!(rename_journal(dir, "missing", "Nope".into()).is_err());
    assert!(clear_journal_auto_key_for_path(dir, "missing", &dir.join("diary.db")).is_err());
    // Mismatched path rejected, preserving key.
    assert!(clear_journal_auto_key_for_path(dir, "j1", &dir.join("other.db")).is_err());
    assert_eq!(fs::read(dir.join(CONFIG_FILE)).unwrap(), before);

    // Duplicate/ambiguous IDs rejected everywhere.
    save_journals(dir, &[j1.clone(), j1], "j1").unwrap();
    let dup_before = fs::read(dir.join(CONFIG_FILE)).unwrap();
    assert!(save_active_journal_id(dir, "j1").is_err());
    assert!(save_journal_auto_key(dir, "j1", None).is_err());
    assert!(rename_journal(dir, "j1", "Dup".into()).is_err());
    assert!(set_user_backups_enabled(dir, "j1", false).is_err());
    assert_eq!(fs::read(dir.join(CONFIG_FILE)).unwrap(), dup_before);
}

#[test]
fn test_concurrent_rename_and_backup_prefs_preserve_all_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let key = "cd".repeat(32);
    let j1 = local_only_journal(&dir, "j1", "Initial", &key);
    let j2 = local_only_journal(&dir, "j2", "Second", &"ef".repeat(32));
    save_journals(&dir, &[j1, j2], "j1").unwrap();

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let d1 = dir.clone();
    let tx1 = done_tx.clone();
    let t1 = std::thread::spawn(move || {
        for i in 0..20 {
            rename_journal(&d1, "j1", format!("Renamed-{i}")).unwrap();
        }
        tx1.send("rename").unwrap();
    });
    let d2 = dir.clone();
    let tx2 = done_tx.clone();
    let t2 = std::thread::spawn(move || {
        for i in 0..20 {
            set_user_backups_enabled(&d2, "j1", i % 2 == 0).unwrap();
        }
        tx2.send("prefs").unwrap();
    });
    let d3 = dir.clone();
    let t3 = std::thread::spawn(move || {
        for _ in 0..20 {
            select_active_journal(&d3, "j2").unwrap();
            select_active_journal(&d3, "j1").unwrap();
        }
        done_tx.send("switch").unwrap();
    });

    // Bounded timeout detects lock inversion / deadlock.
    for _ in 0..3 {
        done_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("concurrent config updates deadlocked");
    }
    t1.join().unwrap();
    t2.join().unwrap();
    t3.join().unwrap();

    let final_journals = strict_journals(&dir).unwrap();
    assert_eq!(final_journals.len(), 2);
    let f1 = final_journals.iter().find(|j| j.id == "j1").unwrap();
    let f2 = final_journals.iter().find(|j| j.id == "j2").unwrap();
    assert_eq!(f1.name, "Renamed-19");
    assert_eq!(f1.user_backups_enabled, Some(false));
    assert_eq!(f1.auto_key.as_deref(), Some(key.as_str()));
    assert_eq!(f2.auto_key.as_deref(), Some("ef".repeat(32).as_str()));
}

#[test]
fn test_cross_process_config_lock_serializes_external_writer() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let key = "99".repeat(32);
    save_journals(
        &dir,
        &[local_only_journal(&dir, "j1", "Initial", &key)],
        "j1",
    )
    .unwrap();

    // Hold the OS file lock directly (simulating a second process).
    let ext_lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(CONFIG_LOCK_FILE))
        .unwrap();
    ext_lock.lock().unwrap();

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let dir_clone = dir.clone();
    let writer = std::thread::spawn(move || {
        rename_journal(&dir_clone, "j1", "AfterLock".to_string()).unwrap();
        done_tx.send(()).unwrap();
    });

    // While the external OS lock is held, the writer must block rather than clobber config.
    assert!(
        done_rx
            .recv_timeout(std::time::Duration::from_millis(120))
            .is_err(),
        "writer should wait on the cross-process lock"
    );

    drop(ext_lock);
    done_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("writer should complete once cross-process lock is released");
    writer.join().unwrap();

    let loaded = strict_journals(&dir).unwrap();
    assert_eq!(loaded[0].name, "AfterLock");
    assert_eq!(loaded[0].auto_key.as_deref(), Some(key.as_str()));
}
