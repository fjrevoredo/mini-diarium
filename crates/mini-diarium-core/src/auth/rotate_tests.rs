use super::*;
use crate::backup::{create_snapshot, list_snapshots, BackupContext, SnapshotTrigger};
use crate::db::queries::db_settings::read_master_key_generation_conn;
use crate::db::ERR_KEY_REPLACED_ELSEWHERE;
use crate::db::{create_database, create_database_auto, insert_entry, DiaryEntry};

struct Fixture {
    _dir: tempfile::TempDir,
    db_path: std::path::PathBuf,
    backups: std::path::PathBuf,
    private_key: [u8; 32],
    public_key: [u8; 32],
}

impl Fixture {
    fn ctx(&self) -> BackupContext<'_> {
        BackupContext {
            db_path: &self.db_path,
            backups_dir: &self.backups,
            app_version: Some("0.0.0-test"),
        }
    }
}

fn entry(date: &str) -> DiaryEntry {
    DiaryEntry {
        id: 0,
        date: date.to_string(),
        title: format!("Title {date}"),
        text: format!("<p>Body {date}</p>"),
        word_count: 2,
        date_created: format!("{date}T00:00:00Z"),
        date_updated: format!("{date}T00:00:00Z"),
        metadata: None,
        locked: false,
    }
}

fn png(pixel: [u8; 4]) -> Vec<u8> {
    use image::{DynamicImage, RgbaImage};
    let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(1, 1, image::Rgba(pixel)));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut cursor, image::ImageFormat::Png)
        .unwrap();
    cursor.into_inner()
}

/// A journal with every encrypted column filled, a policy MAC, and a password slot plus a
/// keypair slot.
fn full_journal() -> (Fixture, DatabaseConnection) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("diary.db");
    let backups = dir.path().join("backups");
    let db = create_database(&db_path, "pw".to_string()).unwrap();

    let kp = crate::auth::generate_keypair().unwrap();
    let mut public_key = [0u8; 32];
    public_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
    let mut private_key = [0u8; 32];
    private_key.copy_from_slice(&hex::decode(&kp.private_key_hex).unwrap());
    crate::auth::add_keypair_slot(&db, "Key", public_key).unwrap();

    for date in ["2026-01-01", "2026-01-02", "2026-01-03"] {
        let id = insert_entry(&db, &entry(date)).unwrap();
        let tag = crate::db::create_tag(&db, &format!("tag {date}")).unwrap();
        crate::db::add_tag_to_entry(&db, id, tag.id).unwrap();
    }
    let entry_id = crate::db::get_all_entries(&db).unwrap()[0].id;
    // Entry metadata, so the column is not NULL.
    db.conn()
        .execute(
            "UPDATE entries SET entry_metadata_encrypted = ?1 WHERE id = ?2",
            rusqlite::params![cipher::encrypt(db.key(), b"{\"k\":1}").unwrap(), entry_id],
        )
        .unwrap();
    for pixel in [[1, 2, 3, 255], [4, 5, 6, 255]] {
        let image_id =
            crate::db::queries::images::upsert_image(&db, "image/png", &png(pixel)).unwrap();
        db.conn()
            .execute(
                "UPDATE images SET thumbnail_data = ?1 WHERE id = ?2",
                rusqlite::params![cipher::encrypt(db.key(), b"thumb").unwrap(), image_id],
            )
            .unwrap();
    }
    crate::db::add_attachment_to_entry(&db, entry_id, "notes.txt", b"attachment one").unwrap();
    crate::db::add_attachment_to_entry(&db, entry_id, "other.txt", b"attachment two").unwrap();
    crate::db::set_daily_headings(&db, &daily_headings()).unwrap();
    // No production code writes the template name yet, so fill the column directly.
    db.conn()
        .execute(
            "UPDATE entry_templates SET name_encrypted = ?1",
            [cipher::encrypt(db.key(), b"template name").unwrap()],
        )
        .unwrap();
    crate::db::set_db_setting(&db, "require_all_auth", "false").unwrap();
    crate::db::write_require_all_auth_mac(&db).unwrap();

    (
        Fixture {
            _dir: dir,
            db_path,
            backups,
            private_key,
            public_key,
        },
        db,
    )
}

fn daily_headings() -> Vec<String> {
    vec!["Private".to_string(), "Health".to_string()]
}

fn password_material(password: &str) -> RotationMaterial {
    RotationMaterial {
        password: Some(Zeroizing::new(password.to_string())),
        ..Default::default()
    }
}

/// Every encrypted value of the inventory, as raw ciphertext.
fn all_ciphertexts(conn: &rusqlite::Connection) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for sql in [
        "SELECT title_encrypted FROM entries",
        "SELECT text_encrypted FROM entries",
        "SELECT entry_metadata_encrypted FROM entries WHERE entry_metadata_encrypted IS NOT NULL",
        "SELECT preview_enc FROM entries WHERE preview_enc IS NOT NULL",
        "SELECT name_encrypted FROM tags",
        "SELECT data FROM images",
        "SELECT thumbnail_data FROM images WHERE thumbnail_data IS NOT NULL",
        "SELECT data FROM attachments",
        "SELECT name_encrypted FROM entry_attachments",
        "SELECT name_encrypted FROM entry_templates WHERE name_encrypted IS NOT NULL",
        "SELECT body_encrypted FROM entry_templates",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        let values: Vec<Vec<u8>> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            !values.is_empty(),
            "fixture leaves this column empty: {sql}"
        );
        out.extend(values);
    }
    out
}

fn fingerprints(conn: &rusqlite::Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(sql).unwrap();
    let values = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    values
}

fn copy_key(key: &cipher::Key) -> cipher::Key {
    cipher::Key::from_slice(key.as_bytes()).unwrap()
}

#[test]
fn test_rotation_rewrites_every_encrypted_value_and_slot() {
    let (f, mut db) = full_journal();
    let old_key = copy_key(db.key());
    let tags_before = crate::db::get_all_tags(&db).unwrap();
    let entries_before = crate::db::get_all_entries(&db).unwrap();

    let report = rotate_master_key(&mut db, password_material("pw")).unwrap();
    assert_eq!(report.generation, 1);
    assert_eq!(report.slots, 2);
    assert_ne!(db.key().as_bytes(), old_key.as_bytes());

    // Every value decrypts with the new key and not with the old one.
    for ciphertext in all_ciphertexts(db.conn()) {
        assert!(cipher::decrypt(db.key(), &ciphertext).is_ok());
        assert!(cipher::decrypt(&old_key, &ciphertext).is_err());
    }

    // Keyed values equal the new-key values.
    let tag_fps = fingerprints(db.conn(), "SELECT name_fingerprint FROM tags ORDER BY id");
    let expected: Vec<String> = tags_before
        .iter()
        .map(|t| cipher::tag_name_fingerprint(db.key(), &t.name))
        .collect();
    assert_eq!(tag_fps, expected);
    let image_fps = fingerprints(db.conn(), "SELECT fingerprint FROM images ORDER BY id");
    assert_eq!(
        image_fps,
        vec![
            cipher::image_fingerprint(db.key(), &png([1, 2, 3, 255])),
            cipher::image_fingerprint(db.key(), &png([4, 5, 6, 255])),
        ]
    );
    let attachment_fps = fingerprints(db.conn(), "SELECT fingerprint FROM attachments ORDER BY id");
    assert_eq!(
        attachment_fps,
        vec![
            cipher::image_fingerprint(db.key(), b"attachment one"),
            cipher::image_fingerprint(db.key(), b"attachment two"),
        ]
    );
    let mac = crate::db::get_db_setting(&db, "require_all_auth_mac").unwrap();
    let mut session_key = [0u8; 32];
    session_key.copy_from_slice(db.key().as_bytes());
    let expected_mac = {
        let probe = rusqlite::Connection::open_in_memory().unwrap();
        probe
            .execute_batch("CREATE TABLE db_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        write_require_all_auth_mac_conn(&probe, &session_key).unwrap();
        get_db_setting_conn(&probe, "require_all_auth_mac").unwrap()
    };
    assert_eq!(mac, expected_mac);
    assert!(!crate::db::verify_require_all_auth(&db));

    // Dedup still hits: the same tag, image and attachment bytes map to the existing rows.
    let again = crate::db::create_tag(&db, &tags_before[0].name);
    assert!(again.is_err() || again.unwrap().id == tags_before[0].id);
    let image_count: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
        .unwrap();
    crate::db::queries::images::upsert_image(&db, "image/png", &png([1, 2, 3, 255])).unwrap();
    let image_count_after: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
        .unwrap();
    assert_eq!(image_count, image_count_after);

    // The session reads everything with the new key.
    assert_eq!(
        crate::db::get_all_entries(&db).unwrap().len(),
        entries_before.len()
    );
    assert_eq!(
        crate::db::get_daily_headings(&db).unwrap(),
        daily_headings()
    );
    assert_eq!(read_master_key_generation_conn(db.conn()).unwrap(), 1);
    drop(db);

    // Every slot opens with its credential and yields the new key.
    let by_password = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    assert_eq!(by_password.key().as_bytes(), session_key.as_slice());
    let titles: Vec<String> = crate::db::get_all_entries(&by_password)
        .unwrap()
        .into_iter()
        .map(|e| e.title)
        .collect();
    let titles_before: Vec<String> = entries_before.into_iter().map(|e| e.title).collect();
    assert_eq!(titles, titles_before);
    drop(by_password);
    let by_key =
        crate::db::open_database_with_keypair(&f.db_path, f.private_key, &f.backups).unwrap();
    assert_eq!(by_key.key().as_bytes(), session_key.as_slice());
    let _ = f.public_key;
}

#[test]
fn test_rotation_of_a_local_only_journal_needs_the_device_key() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("auto.db");
    let backups = dir.path().join("backups");
    let auto_key = [7u8; 32];
    let mut db = create_database_auto(&db_path, &auto_key).unwrap();
    insert_entry(&db, &entry("2026-02-01")).unwrap();
    let before: Vec<Vec<u8>> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT title_encrypted FROM entries")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };

    assert_eq!(
        rotate_master_key(&mut db, RotationMaterial::default()).unwrap_err(),
        ERR_ROTATION_AUTO_KEY_REQUIRED
    );
    let wrong = RotationMaterial {
        auto_key: Some(Zeroizing::new([8u8; 32])),
        ..Default::default()
    };
    assert_eq!(
        rotate_master_key(&mut db, wrong).unwrap_err(),
        ERR_ROTATION_AUTO_KEY_REQUIRED
    );
    let unchanged: Vec<Vec<u8>> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT title_encrypted FROM entries")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(before, unchanged);

    let right = RotationMaterial {
        auto_key: Some(Zeroizing::new(auto_key)),
        ..Default::default()
    };
    rotate_master_key(&mut db, right).unwrap();
    let session = copy_key(db.key());
    drop(db);
    let reopened = crate::db::open_database_auto(&db_path, &auto_key, &backups).unwrap();
    assert_eq!(reopened.key().as_bytes(), session.as_bytes());
    assert_eq!(crate::db::get_all_entries(&reopened).unwrap().len(), 1);
}

#[test]
fn test_rotation_refuses_missing_or_wrong_material_and_writes_nothing() {
    let (f, mut db) = full_journal();
    let before = std::fs::read(&f.db_path).unwrap();
    let old_key = copy_key(db.key());

    assert_eq!(
        rotate_master_key(&mut db, RotationMaterial::default()).unwrap_err(),
        ERR_ROTATION_PASSWORD_REQUIRED
    );
    assert_eq!(
        rotate_master_key(&mut db, password_material("wrong")).unwrap_err(),
        "Incorrect password"
    );
    // A key file that is not registered here.
    let other = crate::auth::generate_keypair().unwrap();
    let mut other_key = [0u8; 32];
    other_key.copy_from_slice(&hex::decode(&other.private_key_hex).unwrap());
    let unregistered = RotationMaterial {
        password: Some(Zeroizing::new("pw".to_string())),
        private_key: Some(Zeroizing::new(other_key)),
        ..Default::default()
    };
    assert_eq!(
        rotate_master_key(&mut db, unregistered).unwrap_err(),
        ERR_ROTATION_PROOF
    );

    assert_eq!(db.key().as_bytes(), old_key.as_bytes());
    assert_eq!(std::fs::read(&f.db_path).unwrap(), before);
}

#[test]
fn test_rotation_with_a_key_file_proof_on_a_journal_without_a_password() {
    let (f, mut db) = full_journal();
    let (password_slot, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
    crate::db::delete_auth_slot(&db, password_slot).unwrap();

    let material = RotationMaterial {
        private_key: Some(Zeroizing::new(f.private_key)),
        ..Default::default()
    };
    let report = rotate_master_key(&mut db, material).unwrap();
    assert_eq!(report.slots, 1);
    let session = copy_key(db.key());
    drop(db);
    let reopened =
        crate::db::open_database_with_keypair(&f.db_path, f.private_key, &f.backups).unwrap();
    assert_eq!(reopened.key().as_bytes(), session.as_bytes());
}

#[test]
fn test_an_interrupted_rotation_rolls_back_completely() {
    let (f, mut db) = full_journal();
    let old_key = copy_key(db.key());
    let before = all_ciphertexts(db.conn());
    let slots_before: Vec<Vec<u8>> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT wrapped_key FROM auth_slots ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };

    // Fail after half the rows were rewritten.
    fail_after_rows_for_tests(Some(4));
    let result = rotate_master_key(&mut db, password_material("pw"));
    fail_after_rows_for_tests(None);
    assert_eq!(result.unwrap_err(), "Injected rotation failure");

    assert_eq!(db.key().as_bytes(), old_key.as_bytes());
    assert_eq!(all_ciphertexts(db.conn()), before);
    let slots_after: Vec<Vec<u8>> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT wrapped_key FROM auth_slots ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(slots_after, slots_before);
    assert_eq!(read_master_key_generation_conn(db.conn()).unwrap(), 0);
    drop(db);

    let reopened = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    assert_eq!(reopened.key().as_bytes(), old_key.as_bytes());
    assert_eq!(crate::db::get_all_entries(&reopened).unwrap().len(), 3);
}

#[test]
fn test_rotation_is_refused_inside_another_write() {
    let (_f, mut db) = full_journal();
    db.conn().execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(rotate_master_key(&mut db, password_material("pw")).is_err());
    db.conn().execute_batch("ROLLBACK").unwrap();
}

#[test]
fn test_a_snapshot_from_before_the_rotation_cannot_replace_the_journal() {
    let (f, mut db) = full_journal();
    create_snapshot(&db, &f.ctx(), SnapshotTrigger::Manual).unwrap();
    let target = list_snapshots(&f.backups).unwrap()[0].file_name.clone();

    rotate_master_key(&mut db, password_material("pw")).unwrap();

    let outcome = crate::backup::restore_from_snapshot(db, &f.ctx(), &target);
    assert!(!outcome.restored);
    assert!(outcome.safety_snapshot.is_none());
    // The snapshot still opens read-only with the password it was taken with.
    let snapshot = crate::backup::open_snapshot_readonly(
        &f.backups.join(&target),
        crate::backup::SnapshotCredential::Password("pw".to_string()),
    )
    .unwrap();
    assert_eq!(
        crate::backup::list_snapshot_entries(&snapshot)
            .unwrap()
            .len(),
        3
    );
}

/// Every 32-byte window of `file`, used directly and through the v2 HKDF step.
fn candidate_keys(file: &[u8]) -> impl Iterator<Item = cipher::Key> + '_ {
    use hkdf::Hkdf;
    use sha2::Sha256;
    (0..=file.len().saturating_sub(32)).flat_map(move |start| {
        let window = &file[start..start + 32];
        let mut expanded = [0u8; 32];
        Hkdf::<Sha256>::new(None, window)
            .expand(b"mini-diarium:password-slot:v2", &mut expanded)
            .unwrap();
        [
            cipher::Key::from_slice(window).unwrap(),
            cipher::Key::from_slice(&expanded).unwrap(),
        ]
    })
}

#[test]
fn test_after_upgrade_and_rotation_the_file_yields_no_key_without_the_password() {
    // A journal as an older release wrote it: original-layout password slot and the v1/v2
    // `metadata` password rows.
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("diary.db");
    let backups = dir.path().join("backups");
    let old_master = {
        let db = create_database(&db_path, "pw".to_string()).unwrap();
        insert_entry(&db, &entry("2026-03-01")).unwrap();
        crate::auth::rewrite_password_slots_original_layout_for_tests(&db, "pw").unwrap();
        db.conn()
            .execute_batch(
                "INSERT INTO metadata (key, value) VALUES ('password_hash', 'x'), ('salt', 'y');
                 UPDATE schema_version SET version = 14;",
            )
            .unwrap();
        copy_key(db.key())
    };

    // Unlock (migrates to v15), upgrade the slot, rotate.
    let mut db = crate::db::open_database(&db_path, "pw".to_string(), &backups).unwrap();
    assert!(crate::auth::upgrade_password_slot_format(&db, "pw").unwrap());
    rotate_master_key(&mut db, password_material("pw")).unwrap();
    let new_master = copy_key(db.key());
    let (_, slot) = crate::db::get_password_slot(&db).unwrap().unwrap();
    let title: Vec<u8> = db
        .conn()
        .query_row("SELECT title_encrypted FROM entries", [], |r| r.get(0))
        .unwrap();
    drop(db);

    let file = std::fs::read(&db_path).unwrap();
    assert!(
        !file
            .windows(32)
            .any(|w| w == new_master.as_bytes() || w == old_master.as_bytes()),
        "a master key is stored in the file"
    );
    let header_len = slot.len() - 60;
    let (header, sealed) = slot.split_at(header_len);
    for key in candidate_keys(&file) {
        assert!(cipher::decrypt_with_aad(&key, sealed, header).is_err());
        assert!(cipher::decrypt(&key, &title).is_err());
    }
    // The pre-rotation key decrypts nothing that is stored now.
    assert!(cipher::decrypt(&old_master, &title).is_err());
    let conn = crate::db::schema::open_connection(&db_path).unwrap();
    let legacy_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM metadata WHERE key IN ('password_hash', 'salt')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(legacy_rows, 0);
    assert!(cipher::decrypt(&new_master, &title).is_ok());
}

fn slot_wraps(conn: &rusqlite::Connection) -> Vec<Vec<u8>> {
    let mut stmt = conn
        .prepare("SELECT wrapped_key FROM auth_slots ORDER BY id")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn test_a_handle_with_a_replaced_key_refuses_every_write_and_writes_nothing() {
    let (f, mut a) = full_journal();
    let b = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();

    rotate_master_key(&mut a, password_material("pw")).unwrap();
    assert_eq!(a.master_key_generation, 1);
    let ciphertexts_before = all_ciphertexts(a.conn());
    let slots_before = slot_wraps(a.conn());
    let first_id = crate::db::get_all_entries(&a).unwrap()[0].id;

    let refused = |result: Result<(), String>| {
        assert_eq!(result.unwrap_err(), ERR_KEY_REPLACED_ELSEWHERE);
    };
    refused(crate::db::insert_entry_with_images(&b, &entry("2026-02-01")).map(|_| ()));
    refused(crate::db::update_entry_with_images(
        &b,
        first_id,
        "Changed",
        "<p>changed</p>",
        None,
    ));
    refused(crate::auth::add_password_slot(&b, "Second", "other").map(|_| ()));
    refused(crate::db::create_tag(&b, "late tag").map(|_| ()));
    refused(crate::db::rename_tag(&b, 1, "renamed"));
    refused(crate::db::write_require_all_auth_mac(&b));
    refused(
        crate::db::queries::images::upsert_image(&b, "image/png", &png([9, 9, 9, 255])).map(|_| ()),
    );
    refused(crate::db::add_attachment_to_entry(&b, first_id, "late.txt", b"late").map(|_| ()));
    // The refusals leave no transaction open on the stale handle.
    assert!(b.conn().is_autocommit());
    assert_eq!(b.write_depth.get(), 0);

    assert_eq!(all_ciphertexts(a.conn()), ciphertexts_before);
    assert_eq!(slot_wraps(a.conn()), slots_before);
    assert_eq!(crate::db::get_all_entries(&a).unwrap().len(), 3);
    drop(a);
    drop(b);

    // After a reopen the journal reads in full and takes writes again.
    let reopened = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    assert_eq!(reopened.master_key_generation, 1);
    let entries = crate::db::get_all_entries(&reopened).unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|e| e.title.starts_with("Title ")));
    crate::db::insert_entry_with_images(&reopened, &entry("2026-02-01")).unwrap();
    assert_eq!(crate::db::get_all_entries(&reopened).unwrap().len(), 4);
}

#[test]
fn test_a_second_rotation_through_a_stale_handle_is_refused() {
    let (f, mut a) = full_journal();
    let mut b = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    rotate_master_key(&mut a, password_material("pw")).unwrap();
    let ciphertexts = all_ciphertexts(a.conn());

    // `b` still holds the first key, which no slot unwraps to any more: the proof fails
    // before any write.
    let err = rotate_master_key(&mut b, password_material("pw")).unwrap_err();
    assert_eq!(err, "Incorrect password");
    assert_eq!(all_ciphertexts(a.conn()), ciphertexts);
    assert_eq!(read_master_key_generation_conn(a.conn()).unwrap(), 1);
}

#[test]
fn test_a_slot_added_by_another_handle_during_the_rotation_aborts_it() {
    let (f, mut a) = full_journal();
    let b = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    let old_key = copy_key(a.key());
    let ciphertexts_before = all_ciphertexts(a.conn());
    let slots_before = slot_wraps(a.conn());

    // After the rotation scanned the slots and before its transaction opens, `b` adds a slot
    // that wraps the current key.
    after_scan_hook_for_tests(move || {
        crate::auth::add_password_slot(&b, "Late", "late-pass").unwrap();
    });
    let err = rotate_master_key(&mut a, password_material("pw")).unwrap_err();
    assert_eq!(err, ERR_ROTATION_SLOTS_CHANGED);

    assert_eq!(a.key().as_bytes(), old_key.as_bytes());
    assert_eq!(a.master_key_generation, 0);
    assert_eq!(read_master_key_generation_conn(a.conn()).unwrap(), 0);
    assert_eq!(all_ciphertexts(a.conn()), ciphertexts_before);
    let slots_after = slot_wraps(a.conn());
    assert_eq!(slots_after.len(), slots_before.len() + 1);
    assert_eq!(slots_after[..slots_before.len()], slots_before[..]);
    drop(a);

    // Every slot, including the late one, still opens the journal with the original key.
    let late = PasswordMethod::new("late-pass".to_string())
        .unwrap_master_key(slots_after.last().unwrap())
        .unwrap();
    assert_eq!(&late.0[..], old_key.as_bytes());
    let reopened = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    assert_eq!(reopened.key().as_bytes(), old_key.as_bytes());
    assert_eq!(crate::db::get_all_entries(&reopened).unwrap().len(), 3);
}

#[test]
fn test_an_unlock_that_overlaps_a_rotation_refuses_writes() {
    let (f, mut a) = full_journal();
    let ciphertexts_before_unlock = all_ciphertexts(a.conn());

    // Between the unlock's generation read and its wrapped-key read, another handle rotates.
    crate::db::schema::after_generation_read_hook_for_tests(move || {
        rotate_master_key(&mut a, password_material("pw")).unwrap();
    });
    let c = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    assert_eq!(
        c.master_key_generation, 0,
        "the generation read before the rotation"
    );
    assert_eq!(read_master_key_generation_conn(c.conn()).unwrap(), 1);
    assert_ne!(all_ciphertexts(c.conn()), ciphertexts_before_unlock);

    // The handle pairs the new key with the old generation: it reads, but never writes.
    assert_eq!(crate::db::get_all_entries(&c).unwrap().len(), 3);
    let ciphertexts = all_ciphertexts(c.conn());
    assert_eq!(
        crate::db::insert_entry_with_images(&c, &entry("2026-02-01")).unwrap_err(),
        ERR_KEY_REPLACED_ELSEWHERE
    );
    assert_eq!(
        crate::db::set_require_all_auth_policy(&c, false).unwrap_err(),
        ERR_KEY_REPLACED_ELSEWHERE
    );
    assert_eq!(all_ciphertexts(c.conn()), ciphertexts);
}

#[test]
fn test_entries_restored_from_a_pre_rotation_snapshot_read_with_the_new_key() {
    let (f, mut db) = full_journal();
    create_snapshot(&db, &f.ctx(), SnapshotTrigger::Manual).unwrap();
    let snapshot_file = list_snapshots(&f.backups).unwrap()[0].file_name.clone();

    rotate_master_key(&mut db, password_material("pw")).unwrap();
    for e in crate::db::get_all_entries(&db).unwrap() {
        crate::db::delete_entry_by_id(&db, e.id).unwrap();
    }
    assert!(crate::db::get_all_entries(&db).unwrap().is_empty());

    let snapshot = crate::backup::open_snapshot_readonly(
        &f.backups.join(&snapshot_file),
        crate::backup::SnapshotCredential::Password("pw".to_string()),
    )
    .unwrap();
    let ids: Vec<i64> = crate::backup::list_snapshot_entries(&snapshot)
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids.len(), 3);
    let outcome = crate::backup::restore_entries_from_snapshot(&db, &snapshot, &ids).unwrap();
    assert_eq!(outcome.restored_ids.len(), 3);
    assert!(outcome.failed.is_none());
    drop(snapshot);
    drop(db);

    // The restored rows carry the new key: a fresh open reads them.
    let reopened = crate::db::open_database(&f.db_path, "pw".to_string(), &f.backups).unwrap();
    let mut titles: Vec<String> = crate::db::get_all_entries(&reopened)
        .unwrap()
        .into_iter()
        .map(|e| e.title)
        .collect();
    titles.sort();
    assert_eq!(
        titles,
        vec!["Title 2026-01-01", "Title 2026-01-02", "Title 2026-01-03"]
    );
    assert_eq!(read_master_key_generation_conn(reopened.conn()).unwrap(), 1);
}
