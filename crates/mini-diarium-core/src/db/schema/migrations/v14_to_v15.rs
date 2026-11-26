use crate::db::schema::DatabaseConnection;
use log::info;
use rusqlite::Connection;

/// `metadata` keys of the v1/v2 journal layout. Nothing reads them after the v2→v3 migration.
pub(crate) const LEGACY_METADATA_KEYS: [&str; 2] = ["password_hash", "salt"];

/// Deletes the v1/v2 `metadata` password rows, if the table and the rows exist.
///
/// Shared by this migration, the v2→v3 migration, the password-slot upgrade and master-key
/// rotation, so every path removes the same rows.
pub(crate) fn delete_legacy_metadata_rows(conn: &Connection) -> Result<(), String> {
    let has_table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'metadata'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect metadata table: {}", e))?;
    if has_table == 0 {
        return Ok(());
    }
    for key in LEGACY_METADATA_KEYS {
        conn.execute("DELETE FROM metadata WHERE key = ?1", [key])
            .map_err(|e| format!("Failed to delete legacy metadata: {}", e))?;
    }
    Ok(())
}

/// Migration v14 → v15: password-slot format v2 and master-key rotation.
///
/// From v15 on, the app writes password slots in format v2, upgrades an original-layout slot
/// on the next password unlock, and can rotate the master key. This step deletes the v1/v2
/// `metadata` password rows, which nothing reads any more.
///
/// Not additive-compatible: an app at v14 would write password slots in the original layout
/// again, and would not know the key-generation guard that keeps a restore from bringing back
/// an older key. So the `min_reader_version` marker is deleted (see `compat.rs`).
pub(super) fn migrate_v14_to_v15(db: &DatabaseConnection) -> Result<(), String> {
    let version = super::read_schema_version(db)?;

    if version < 15 {
        super::run_migration_transaction(db, "Migration v14→v15", |conn| {
            delete_legacy_metadata_rows(conn)
                .map_err(|e| format!("Migration v14→v15 failed: {}", e))?;
            conn.execute(
                "DELETE FROM db_settings WHERE key = 'min_reader_version'",
                [],
            )
            .map_err(|e| format!("Migration v14→v15 failed: {}", e))?;
            conn.execute("UPDATE schema_version SET version = 15", [])
                .map_err(|e| format!("Migration v14→v15 failed: {}", e))?;
            Ok(())
        })?;
        info!("Migrated database from v14 to v15 (password-slot format v2)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::migrate_v14_to_v15;
    use crate::crypto::cipher;
    use crate::db::schema::create::open_connection_in_memory;
    use crate::db::schema::DatabaseConnection;

    fn setup_v14_db(with_metadata: bool) -> DatabaseConnection {
        let conn = open_connection_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
             INSERT INTO schema_version (version) VALUES (14);
             CREATE TABLE db_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO db_settings (key, value) VALUES ('min_reader_version', '14');
             INSERT INTO db_settings (key, value) VALUES ('require_all_auth', 'false');",
        )
        .unwrap();
        if with_metadata {
            conn.execute_batch(
                "CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO metadata (key, value) VALUES ('password_hash', 'legacy-hash');
                 INSERT INTO metadata (key, value) VALUES ('salt', 'legacy-salt');
                 INSERT INTO metadata (key, value) VALUES ('unrelated', 'kept');",
            )
            .unwrap();
        }
        DatabaseConnection::new(conn, cipher::Key::from_slice(&[0u8; 32]).unwrap())
    }

    fn version(db: &DatabaseConnection) -> i32 {
        db.conn()
            .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
            .unwrap()
    }

    fn count(db: &DatabaseConnection, sql: &str) -> i64 {
        db.conn().query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn test_migrate_v14_to_v15_deletes_legacy_rows_and_marker() {
        let db = setup_v14_db(true);
        migrate_v14_to_v15(&db).unwrap();

        assert_eq!(version(&db), 15);
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM metadata WHERE key IN ('password_hash', 'salt')"
            ),
            0
        );
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM metadata WHERE key = 'unrelated'"),
            1,
            "only the legacy password rows are deleted"
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM db_settings WHERE key = 'min_reader_version'"
            ),
            0
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM db_settings WHERE key = 'require_all_auth'"
            ),
            1
        );
    }

    #[test]
    fn test_migrate_v14_to_v15_without_metadata_table() {
        let db = setup_v14_db(false);
        migrate_v14_to_v15(&db).unwrap();
        assert_eq!(version(&db), 15);
    }

    #[test]
    fn test_migrate_v14_to_v15_is_idempotent() {
        let db = setup_v14_db(true);
        migrate_v14_to_v15(&db).unwrap();
        migrate_v14_to_v15(&db).unwrap();
        assert_eq!(version(&db), 15);
    }

    #[test]
    fn test_migrate_v14_to_v15_rolls_back_after_statement_failure() {
        let db = setup_v14_db(true);
        // A trigger that aborts the version update makes the last statement fail.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER block_version BEFORE UPDATE ON schema_version
                 BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
            )
            .unwrap();

        let err = migrate_v14_to_v15(&db).unwrap_err();
        assert!(err.contains("Migration v14→v15 failed"), "got: {}", err);
        assert_eq!(version(&db), 14);
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM metadata WHERE key IN ('password_hash', 'salt')"
            ),
            2,
            "the deletes roll back with the failed step"
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM db_settings WHERE key = 'min_reader_version'"
            ),
            1
        );

        db.conn().execute("BEGIN IMMEDIATE", []).unwrap();
        db.conn().execute("ROLLBACK", []).unwrap();
    }

    #[test]
    fn test_migrate_v14_to_v15_errors_on_malformed_schema_version() {
        let conn = open_connection_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version (version TEXT PRIMARY KEY);
             INSERT INTO schema_version (version) VALUES ('oops');",
        )
        .unwrap();
        let db = DatabaseConnection::new(conn, cipher::Key::from_slice(&[0u8; 32]).unwrap());

        let err = migrate_v14_to_v15(&db).unwrap_err();
        assert!(
            err.contains("Failed to read schema version"),
            "got: {}",
            err
        );
    }
}
