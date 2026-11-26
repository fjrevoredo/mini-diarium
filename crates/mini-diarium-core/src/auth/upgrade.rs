//! Upgrade of password slots to the current format (password-slot format v2).
//!
//! A slot in the original layout still unwraps, but new code writes only format v2. The app
//! calls [`upgrade_password_slot_format`] after a successful password unlock, while the
//! password is at hand. The master key does not change, so entries and every other slot stay
//! valid.

use subtle::ConstantTimeEq;

use crate::auth::password::{is_current_password_slot_format, PasswordMethod};
use crate::db::queries::auth_slots::{
    compare_and_swap_password_slot_wrapped_key, list_password_slot_wraps,
};
use crate::db::queries::with_write_transaction;
use crate::db::DatabaseConnection;

/// Re-wraps every password slot that `password` opens and that is not in the current format.
///
/// Returns `Ok(true)` if at least one slot was re-wrapped, `Ok(false)` if nothing needed to
/// change (or the password opens no such slot). Every write is one compare-and-swap on the
/// slot's old bytes inside one transaction, so a slot changed concurrently is left alone
/// and nothing is written. The re-wrapped key must equal the open session's master key
/// (compared in constant time). The v1/v2 `metadata` password rows are deleted in the same
/// transaction.
pub fn upgrade_password_slot_format(
    db: &DatabaseConnection,
    password: &str,
) -> Result<bool, String> {
    let method = PasswordMethod::new(password.to_string());
    let mut rewraps: Vec<(i64, Vec<u8>, Vec<u8>)> = Vec::new();
    for (slot_id, old_wrap) in list_password_slot_wraps(db)? {
        if is_current_password_slot_format(&old_wrap) {
            continue;
        }
        let Ok(unwrapped) = method.unwrap_master_key(&old_wrap) else {
            continue;
        };
        let session_key: &[u8] = db.key().as_bytes();
        let matches_session: bool = unwrapped.0[..].ct_eq(session_key).into();
        drop(unwrapped);
        if !matches_session {
            continue;
        }
        let new_wrap = method
            .wrap_master_key(db.key().as_bytes())
            .map_err(|e| format!("Failed to wrap master key: {}", e))?;
        rewraps.push((slot_id, old_wrap, new_wrap));
    }
    drop(method);
    if rewraps.is_empty() {
        return Ok(false);
    }

    with_write_transaction(db, || {
        for (slot_id, old_wrap, new_wrap) in &rewraps {
            if !compare_and_swap_password_slot_wrapped_key(db, *slot_id, old_wrap, new_wrap)? {
                return Err(
                    "Password method changed during the upgrade; nothing was written".to_string(),
                );
            }
        }
        crate::db::schema::migrations::delete_legacy_metadata_rows(db.conn())
    })?;
    Ok(true)
}

/// Whether each password slot is in the current format, oldest slot first. Reads only the
/// slot headers; runs no KDF.
pub fn password_slot_formats(db: &DatabaseConnection) -> Result<Vec<bool>, String> {
    Ok(list_password_slot_wraps(db)?
        .iter()
        .map(|(_, wrap)| is_current_password_slot_format(wrap))
        .collect())
}

/// Rewrites every password slot in the original layout with `password`. Test fixtures only:
/// lets the app crate build a journal as an older release wrote it.
#[cfg(any(test, feature = "test-support"))]
pub fn rewrite_password_slots_original_layout_for_tests(
    db: &DatabaseConnection,
    password: &str,
) -> Result<(), String> {
    let method = PasswordMethod::new(password.to_string());
    for (slot_id, _) in list_password_slot_wraps(db)? {
        let original = method.wrap_master_key_original_layout_for_tests(db.key().as_bytes())?;
        crate::db::queries::auth_slots::replace_password_slot_wrapped_key(db, slot_id, &original)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::{create_database, open_database};

    fn slot_wraps(db: &DatabaseConnection) -> Vec<(i64, Vec<u8>)> {
        list_password_slot_wraps(db).unwrap()
    }

    /// A journal whose password slot uses the original layout, as older releases wrote it.
    fn journal_with_original_layout_slot(
        path: &std::path::Path,
        password: &str,
    ) -> DatabaseConnection {
        let db = create_database(path, password.to_string()).unwrap();
        let (slot_id, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        let original = PasswordMethod::new(password.to_string())
            .wrap_master_key_original_layout_for_tests(db.key().as_bytes())
            .unwrap();
        crate::db::queries::auth_slots::replace_password_slot_wrapped_key(&db, slot_id, &original)
            .unwrap();
        db.conn()
            .execute_batch(
                "INSERT INTO metadata (key, value) VALUES ('password_hash', 'x'), ('salt', 'y');",
            )
            .unwrap();
        db
    }

    fn legacy_metadata_rows(db: &DatabaseConnection) -> i64 {
        db.conn()
            .query_row(
                "SELECT COUNT(*) FROM metadata WHERE key IN ('password_hash', 'salt')",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn test_original_layout_slot_is_upgraded_and_still_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("j.db");
        let db = journal_with_original_layout_slot(&path, "pw");
        assert!(!is_current_password_slot_format(&slot_wraps(&db)[0].1));

        assert!(upgrade_password_slot_format(&db, "pw").unwrap());
        assert!(is_current_password_slot_format(&slot_wraps(&db)[0].1));
        assert_eq!(legacy_metadata_rows(&db), 0);
        drop(db);

        let backups = tempfile::tempdir().unwrap();
        let reopened = open_database(&path, "pw".to_string(), backups.path()).unwrap();
        assert!(is_current_password_slot_format(&slot_wraps(&reopened)[0].1));
    }

    #[test]
    fn test_current_format_slot_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let db = create_database(dir.path().join("j.db"), "pw".to_string()).unwrap();
        let before = slot_wraps(&db);
        assert!(!upgrade_password_slot_format(&db, "pw").unwrap());
        assert_eq!(slot_wraps(&db), before);
    }

    #[test]
    fn test_wrong_password_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let db = journal_with_original_layout_slot(&dir.path().join("j.db"), "pw");
        let before = slot_wraps(&db);
        assert!(!upgrade_password_slot_format(&db, "wrong").unwrap());
        assert_eq!(slot_wraps(&db), before);
        assert_eq!(legacy_metadata_rows(&db), 2);
    }

    #[test]
    fn test_slot_for_another_master_key_is_not_rewrapped() {
        let dir = tempfile::tempdir().unwrap();
        let db = journal_with_original_layout_slot(&dir.path().join("j.db"), "pw");
        // A slot the password opens but whose master key is not this session's key.
        let foreign = PasswordMethod::new("pw".to_string())
            .wrap_master_key_original_layout_for_tests(&[9u8; 32])
            .unwrap();
        let (slot_id, _) = crate::db::get_password_slot(&db).unwrap().unwrap();
        crate::db::queries::auth_slots::replace_password_slot_wrapped_key(&db, slot_id, &foreign)
            .unwrap();
        assert!(!upgrade_password_slot_format(&db, "pw").unwrap());
        assert_eq!(slot_wraps(&db)[0].1, foreign);
    }

    #[test]
    fn test_compare_and_swap_refuses_a_changed_slot() {
        let dir = tempfile::tempdir().unwrap();
        let db = journal_with_original_layout_slot(&dir.path().join("j.db"), "pw");
        let (slot_id, old) = slot_wraps(&db).remove(0);
        // Another writer changes the slot after it was read.
        crate::db::queries::auth_slots::replace_password_slot_wrapped_key(&db, slot_id, b"other")
            .unwrap();
        assert!(!compare_and_swap_password_slot_wrapped_key(&db, slot_id, &old, b"new").unwrap());
        assert_eq!(slot_wraps(&db)[0].1, b"other".to_vec());
    }
}
