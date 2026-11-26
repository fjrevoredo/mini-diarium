//! Password replacement through fresh proof of a registered key file (TODO-0165).
//!
//! A registered key file already unlocks the journal on its own, so every registered
//! credential is a peer: fresh proof of one may re-wrap the password slot (DEC-003 in the
//! TODO-0165 plan). This is not recovery. The key file must be registered on **this**
//! journal, and the master key it unwraps must be the open session's master key.
//!
//! The replacement is refused whenever the journal requires all authentication methods, and
//! whenever that policy cannot be read with certainty. No step here writes a slot timestamp,
//! so a refused attempt leaves every credential as it was.

use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::db::DatabaseConnection;

/// Refusal while the journal requires all authentication methods, or while that policy
/// cannot be read with certainty.
pub const ERR_KEY_FILE_REPLACEMENT_POLICY: &str =
    "Password replacement with a key file is not available while all authentication methods are required";

/// Refusal when the key file is not registered on this journal, or does not unwrap this
/// session's master key. One message for both, so a caller learns nothing about which.
pub const ERR_KEY_FILE_NOT_ACCEPTED: &str = "Key file does not match any registered key";

/// Whether the effective policy allows a single credential to replace the password.
///
/// Allowed only when `require_all_auth` is absent or exactly `"false"`, **and** no
/// `require_all_auth_mac` row exists, **and** the legacy `config.json` flag is false. A MAC
/// without a flag is a partial disable and refuses. `Err` means the policy could not be read;
/// callers must treat it as a refusal.
pub fn key_file_replacement_policy_allows(
    db: &DatabaseConnection,
    legacy_config_requires_all: bool,
) -> Result<bool, String> {
    use crate::db::queries::db_settings::get_db_setting_checked;
    let flag = get_db_setting_checked(db, "require_all_auth")?;
    let mac = get_db_setting_checked(db, "require_all_auth_mac")?;
    let flag_off = matches!(flag.as_deref(), None | Some("false"));
    Ok(flag_off && mac.is_none() && !legacy_config_requires_all)
}

/// Whether this session can offer password replacement with a key file: the policy allows
/// it, a password slot exists, and at least one key file is registered. Read-only.
pub fn can_replace_password_with_key_file(
    db: &DatabaseConnection,
    legacy_config_requires_all: bool,
) -> Result<bool, String> {
    if !key_file_replacement_policy_allows(db, legacy_config_requires_all)? {
        return Ok(false);
    }
    let slots = crate::db::list_auth_slots(db)?;
    let has_password = slots.iter().any(|s| s.slot_type == "password");
    let has_key_file = slots.iter().any(|s| s.slot_type == "keypair");
    Ok(has_password && has_key_file)
}

/// Replaces the password slot's wrapped key after fresh proof of a registered key file.
///
/// Order: reject an empty password, establish the policy, find the password slot, find the
/// keypair slot for the key's public key, unwrap it, compare the result with the session's
/// master key in constant time, wrap the session key with the new password, and update the
/// existing password row in one statement. The master key is reused, so entries and every
/// other slot stay valid. The private key is owned here and zeroized on drop.
pub fn replace_password_with_key_file(
    db: &DatabaseConnection,
    legacy_config_requires_all: bool,
    private_key: Zeroizing<[u8; 32]>,
    new_password: &str,
) -> Result<(), String> {
    if new_password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }
    if !key_file_replacement_policy_allows(db, legacy_config_requires_all)? {
        return Err(ERR_KEY_FILE_REPLACEMENT_POLICY.to_string());
    }

    let (password_slot_id, _) =
        crate::db::get_password_slot(db)?.ok_or("No password auth method found")?;

    // Fresh proof: the key must be registered here and must unwrap this session's key.
    // The secret moves from the zeroizing buffer straight into the zeroize-on-drop method;
    // no plain array holds it on the way.
    let mut method = crate::auth::PrivateKeyMethod {
        private_key: [0u8; 32],
    };
    method.private_key.copy_from_slice(&private_key[..]);
    drop(private_key);
    let public_key = method.public_key();
    let (_, keypair_wrap) =
        crate::db::get_keypair_slot_by_pubkey(db, &public_key)?.ok_or(ERR_KEY_FILE_NOT_ACCEPTED)?;
    let unwrapped = method
        .unwrap_master_key(&keypair_wrap)
        .map_err(|_| ERR_KEY_FILE_NOT_ACCEPTED.to_string())?;
    drop(method);
    // `ct_eq` on slices also returns false for a length mismatch, without a timing branch on
    // the contents.
    let session_key: &[u8] = db.key().as_bytes();
    let matches_session: bool = unwrapped.0[..].ct_eq(session_key).into();
    drop(unwrapped);
    if !matches_session {
        return Err(ERR_KEY_FILE_NOT_ACCEPTED.to_string());
    }

    // Same master key, new wrap: entries and every other slot stay valid.
    let new_wrap = crate::auth::PasswordMethod::new(new_password.to_string())
        .wrap_master_key(db.key().as_bytes())
        .map_err(|e| format!("Failed to wrap master key: {}", e))?;
    crate::db::queries::auth_slots::replace_password_slot_wrapped_key(
        db,
        password_slot_id,
        &new_wrap,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::{create_database, open_database, open_database_with_keypair};

    /// One raw `auth_slots` row, compared byte for byte.
    type SlotRow = (
        i64,
        String,
        String,
        Option<Vec<u8>>,
        Vec<u8>,
        String,
        Option<String>,
    );

    fn slot_rows(db: &DatabaseConnection) -> Vec<SlotRow> {
        let mut stmt = db
            .conn()
            .prepare(
                "SELECT id, type, label, public_key, wrapped_key, created_at, last_used \
                 FROM auth_slots ORDER BY id",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        db_path: std::path::PathBuf,
        backups: std::path::PathBuf,
        private_key: [u8; 32],
    }

    impl Fixture {
        fn key(&self) -> Zeroizing<[u8; 32]> {
            Zeroizing::new(self.private_key)
        }
    }

    /// A journal with password "old-pass", one registered key file, and one entry.
    fn fixture() -> (Fixture, DatabaseConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("diary.db");
        let backups = dir.path().join("backups");
        let db = create_database(&db_path, "old-pass".to_string()).unwrap();
        let kp = crate::auth::generate_keypair().unwrap();
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        let mut private_key = [0u8; 32];
        private_key.copy_from_slice(&hex::decode(&kp.private_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "Key", public_key).unwrap();
        crate::db::insert_entry(
            &db,
            &crate::db::DiaryEntry {
                id: 0,
                date: "2026-11-25".to_string(),
                title: "Synthetic".to_string(),
                text: "<p>synthetic body</p>".to_string(),
                word_count: 2,
                date_created: "2026-11-25T00:00:00Z".to_string(),
                date_updated: "2026-11-25T00:00:00Z".to_string(),
                metadata: None,
                locked: false,
            },
        )
        .unwrap();
        (
            Fixture {
                _dir: dir,
                db_path,
                backups,
                private_key,
            },
            db,
        )
    }

    fn reads_entry(db: &DatabaseConnection) -> bool {
        crate::db::get_entries_by_date(db, "2026-11-25")
            .map(|e| e.len() == 1 && e[0].text == "<p>synthetic body</p>")
            .unwrap_or(false)
    }

    fn assert_old_password_kept(f: &Fixture) {
        let db = open_database(&f.db_path, "old-pass".to_string(), &f.backups)
            .expect("a refused replacement must keep the old password");
        assert!(reads_entry(&db));
    }

    fn snapshot(db: &DatabaseConnection, f: &Fixture) -> String {
        let ctx = crate::backup::BackupContext {
            db_path: &f.db_path,
            backups_dir: &f.backups,
            app_version: None,
        };
        crate::backup::create_snapshot(db, &ctx, crate::backup::SnapshotTrigger::Manual)
            .unwrap()
            .created()
            .expect("a manual snapshot is always taken")
            .file_name
            .clone()
    }

    fn opens_snapshot(f: &Fixture, name: &str, cred: crate::backup::SnapshotCredential) -> bool {
        crate::backup::open_snapshot_file(&f.backups, name, cred)
            .map(|db| reads_entry(&db))
            .unwrap_or(false)
    }

    #[test]
    fn test_replace_password_with_key_file_success_preserves_slots_and_snapshots() {
        let (f, db) = fixture();
        let original_snapshot = snapshot(&db, &f);
        let before = slot_rows(&db);

        replace_password_with_key_file(&db, false, f.key(), "new-pass").unwrap();

        let after = slot_rows(&db);
        assert_eq!(before.len(), after.len());
        for (b, a) in before.iter().zip(after.iter()) {
            if b.1 == "password" {
                // Same row: id, type, label, created_at, last_used. Only the wrap changed.
                assert_eq!(
                    (b.0, &b.1, &b.2, &b.3, &b.5, &b.6),
                    (a.0, &a.1, &a.2, &a.3, &a.5, &a.6)
                );
                assert_ne!(b.4, a.4, "the password wrap must change");
            } else {
                assert_eq!(b, a, "every other slot must stay byte-identical");
            }
        }

        let later_snapshot = snapshot(&db, &f);
        drop(db);

        // The live journal opens with the new password and the key file, never the old one.
        let by_password = open_database(&f.db_path, "new-pass".to_string(), &f.backups).unwrap();
        assert!(reads_entry(&by_password));
        drop(by_password);
        let by_key = open_database_with_keypair(&f.db_path, f.private_key, &f.backups).unwrap();
        assert!(reads_entry(&by_key));
        drop(by_key);
        assert!(open_database(&f.db_path, "old-pass".to_string(), &f.backups).is_err());

        use crate::backup::SnapshotCredential as C;
        // The earlier snapshot keeps its captured credentials.
        assert!(opens_snapshot(
            &f,
            &original_snapshot,
            C::Password("old-pass".into())
        ));
        assert!(opens_snapshot(
            &f,
            &original_snapshot,
            C::PrivateKey(f.private_key)
        ));
        assert!(!opens_snapshot(
            &f,
            &original_snapshot,
            C::Password("new-pass".into())
        ));
        // A snapshot after the change carries the new password and the key file.
        assert!(opens_snapshot(
            &f,
            &later_snapshot,
            C::Password("new-pass".into())
        ));
        assert!(opens_snapshot(
            &f,
            &later_snapshot,
            C::PrivateKey(f.private_key)
        ));
        assert!(!opens_snapshot(
            &f,
            &later_snapshot,
            C::Password("old-pass".into())
        ));
    }

    /// Runs a refused attempt and checks it changed no slot and kept the old password.
    fn assert_refused(
        f: &Fixture,
        db: DatabaseConnection,
        legacy: bool,
        key: Zeroizing<[u8; 32]>,
        new_password: &str,
        expected: &str,
    ) {
        let before = slot_rows(&db);
        let err = replace_password_with_key_file(&db, legacy, key, new_password).unwrap_err();
        assert!(err.contains(expected), "expected {expected:?}, got {err:?}");
        assert_eq!(
            before,
            slot_rows(&db),
            "a refused attempt must not touch any slot"
        );
        drop(db);
        assert_old_password_kept(f);
    }

    #[test]
    fn test_replace_password_writes_the_current_slot_format() {
        let (f, db) = fixture();
        crate::auth::rewrite_password_slots_original_layout_for_tests(&db, "old-pass").unwrap();
        assert_eq!(
            crate::auth::password_slot_formats(&db).unwrap(),
            vec![false]
        );

        replace_password_with_key_file(&db, false, f.key(), "new-pass").unwrap();
        assert_eq!(crate::auth::password_slot_formats(&db).unwrap(), vec![true]);
    }

    #[test]
    fn test_replace_password_rejects_empty_password() {
        let (f, db) = fixture();
        let key = f.key();
        assert_refused(&f, db, false, key, "", "Password cannot be empty");
    }

    #[test]
    fn test_replace_password_rejects_unregistered_key() {
        let (f, db) = fixture();
        let other = Zeroizing::new([9u8; 32]);
        assert_refused(&f, db, false, other, "new-pass", ERR_KEY_FILE_NOT_ACCEPTED);
    }

    #[test]
    fn test_replace_password_rejects_require_all_enabled() {
        let (f, db) = fixture();
        crate::db::set_db_setting(&db, "require_all_auth", "true").unwrap();
        crate::db::write_require_all_auth_mac(&db).unwrap();
        let key = f.key();
        assert_refused(
            &f,
            db,
            false,
            key,
            "new-pass",
            ERR_KEY_FILE_REPLACEMENT_POLICY,
        );
    }

    #[test]
    fn test_replace_password_rejects_legacy_config_flag() {
        let (f, db) = fixture();
        let key = f.key();
        assert_refused(
            &f,
            db,
            true,
            key,
            "new-pass",
            ERR_KEY_FILE_REPLACEMENT_POLICY,
        );
    }

    #[test]
    fn test_replace_password_rejects_journal_without_password_slot() {
        let (f, db) = fixture();
        let (pw_id, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        crate::db::delete_auth_slot(&db, pw_id).unwrap();
        let before = slot_rows(&db);
        let err = replace_password_with_key_file(&db, false, f.key(), "new-pass").unwrap_err();
        assert!(err.contains("No password auth method found"), "got {err:?}");
        assert_eq!(before, slot_rows(&db));
    }

    /// A slot registered for this key whose wrap holds a different master key: the unwrap
    /// succeeds, so only the constant-time comparison with the session key can refuse it.
    #[test]
    fn test_replace_password_rejects_key_that_unwraps_a_different_master_key() {
        let (f, db) = fixture();
        let public_key = crate::auth::derive_public_key(f.private_key);
        let foreign = crate::auth::KeypairMethod { public_key }
            .wrap_master_key(&[7u8; 32])
            .unwrap();
        db.conn()
            .execute(
                "UPDATE auth_slots SET wrapped_key = ?1 WHERE type = 'keypair'",
                rusqlite::params![foreign],
            )
            .unwrap();
        let key = f.key();
        assert_refused(&f, db, false, key, "new-pass", ERR_KEY_FILE_NOT_ACCEPTED);
    }

    #[test]
    fn test_replace_password_rejects_corrupt_keypair_wrap() {
        let (f, db) = fixture();
        db.conn()
            .execute(
                "UPDATE auth_slots SET wrapped_key = zeroblob(92) WHERE type = 'keypair'",
                [],
            )
            .unwrap();
        let key = f.key();
        assert_refused(&f, db, false, key, "new-pass", ERR_KEY_FILE_NOT_ACCEPTED);
    }

    /// A failing UPDATE must surface as an error and leave the old wrap in place.
    #[test]
    fn test_replace_password_surfaces_a_failed_update() {
        let (f, db) = fixture();
        db.conn()
            .execute_batch(
                "CREATE TRIGGER refuse_slot_update BEFORE UPDATE ON auth_slots \
                 BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
            )
            .unwrap();
        let before = slot_rows(&db);
        let err = replace_password_with_key_file(&db, false, f.key(), "new-pass").unwrap_err();
        assert!(err.contains("Failed to update auth slot"), "got {err:?}");
        assert_eq!(before, slot_rows(&db));
        db.conn()
            .execute_batch("DROP TRIGGER refuse_slot_update;")
            .unwrap();
        drop(db);
        assert_old_password_kept(&f);
    }

    /// The checked update refuses a row that is not a password slot, and a missing id.
    #[test]
    fn test_replace_password_slot_update_requires_exactly_one_password_row() {
        let (_f, db) = fixture();
        let before = slot_rows(&db);
        let keypair_id = before.iter().find(|r| r.1 == "keypair").unwrap().0;
        let update = crate::db::queries::auth_slots::replace_password_slot_wrapped_key;
        assert!(update(&db, keypair_id, b"x").is_err());
        assert!(update(&db, 9_999, b"x").is_err());
        assert_eq!(before, slot_rows(&db));
    }

    /// The policy table from Task 2 step 3. Only flag absent/"false" with no MAC and a false
    /// legacy flag allows the replacement.
    #[test]
    fn test_key_file_replacement_policy_table() {
        // (flag, mac, legacy config flag, allowed)
        let cases: &[(Option<&str>, bool, bool, bool)] = &[
            (None, false, false, true),
            (Some("false"), false, false, true),
            (None, false, true, false),
            (Some("false"), false, true, false),
            (Some("true"), true, false, false),
            (Some("true"), false, false, false),
            (None, true, false, false),
            (Some("false"), true, false, false),
            (Some("TRUE"), false, false, false),
            (Some("1"), false, false, false),
            (Some(""), false, false, false),
        ];
        for &(flag, mac, legacy, allowed) in cases {
            let (_f, db) = fixture();
            if let Some(v) = flag {
                crate::db::set_db_setting(&db, "require_all_auth", v).unwrap();
            }
            if mac {
                crate::db::write_require_all_auth_mac(&db).unwrap();
            }
            assert_eq!(
                key_file_replacement_policy_allows(&db, legacy),
                Ok(allowed),
                "flag {flag:?}, mac {mac}, legacy {legacy}"
            );
            assert_eq!(
                can_replace_password_with_key_file(&db, legacy),
                Ok(allowed),
                "eligibility must use the same policy: flag {flag:?}, mac {mac}, legacy {legacy}"
            );
        }
    }

    /// A `db_settings` read failure is an error, never "the policy is off".
    #[test]
    fn test_key_file_replacement_policy_fails_closed_on_read_error() {
        let (f, db) = fixture();
        db.conn().execute_batch("DROP TABLE db_settings;").unwrap();
        assert!(key_file_replacement_policy_allows(&db, false).is_err());
        assert!(can_replace_password_with_key_file(&db, false).is_err());
        let key = f.key();
        let before = slot_rows(&db);
        assert!(replace_password_with_key_file(&db, false, key, "new-pass").is_err());
        assert_eq!(before, slot_rows(&db));
    }

    #[test]
    fn test_can_replace_requires_password_and_key_file_slots() {
        let dir = tempfile::tempdir().unwrap();
        let db = create_database(dir.path().join("diary.db"), "pw".to_string()).unwrap();
        assert_eq!(can_replace_password_with_key_file(&db, false), Ok(false));

        let (_f, db) = fixture();
        assert_eq!(can_replace_password_with_key_file(&db, false), Ok(true));
        let (pw_id, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        crate::db::delete_auth_slot(&db, pw_id).unwrap();
        assert_eq!(can_replace_password_with_key_file(&db, false), Ok(false));
    }
}
