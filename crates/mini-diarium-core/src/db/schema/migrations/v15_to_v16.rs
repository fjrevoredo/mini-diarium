use crate::db::schema::DatabaseConnection;
use log::info;

/// Migration v15 → v16: Add the `entry_templates` table.
///
/// The table holds the heading list of the journal: one row with `kind = 'heading_list'` and
/// an encrypted body. `name_encrypted` and `position` are for named templates and stay unused
/// until those exist.
///
/// Not additive-compatible: a v15 app can replace the encryption key, and it would leave the
/// rows of this table encrypted with the old key. So the `min_reader_version` marker is
/// deleted (see `compat.rs`).
pub(super) fn migrate_v15_to_v16(db: &DatabaseConnection) -> Result<(), String> {
    let version = super::read_schema_version(db)?;

    if version < 16 {
        super::run_migration_transaction(db, "Migration v15→v16", |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS entry_templates (
                     id             INTEGER PRIMARY KEY AUTOINCREMENT,
                     kind           TEXT    NOT NULL,
                     name_encrypted BLOB,
                     body_encrypted BLOB    NOT NULL,
                     position       INTEGER NOT NULL DEFAULT 0,
                     created_at     TEXT    NOT NULL,
                     updated_at     TEXT    NOT NULL
                 );
                 DELETE FROM db_settings WHERE key = 'min_reader_version';
                 UPDATE schema_version SET version = 16;",
            )
            .map_err(|e| format!("Migration v15→v16 failed: {}", e))
        })?;
        info!("Migrated database from v15 to v16 (added the entry_templates table)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::migrate_v15_to_v16;
    use crate::crypto::cipher;
    use crate::db::schema::create::open_connection_in_memory;
    use crate::db::schema::DatabaseConnection;

    fn setup_v15_db() -> DatabaseConnection {
        let conn = open_connection_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
             INSERT INTO schema_version (version) VALUES (15);
             CREATE TABLE db_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO db_settings (key, value) VALUES ('min_reader_version', '15');
             INSERT INTO db_settings (key, value) VALUES ('require_all_auth', 'false');",
        )
        .unwrap();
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

    /// Name, type, NOT NULL, default and primary-key flag of each column, in order.
    fn columns(db: &DatabaseConnection) -> Vec<(String, String, bool, Option<String>, bool)> {
        let mut stmt = db
            .conn()
            .prepare(
                "SELECT name, type, \"notnull\", dflt_value, pk
                 FROM pragma_table_info('entry_templates') ORDER BY cid",
            )
            .unwrap();
        let columns = stmt
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        columns
    }

    #[test]
    fn test_migrate_v15_to_v16_creates_entry_templates() {
        let db = setup_v15_db();
        migrate_v15_to_v16(&db).unwrap();

        assert_eq!(version(&db), 16);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM entry_templates"), 0);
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
            1,
            "only the marker is deleted"
        );
    }

    #[test]
    fn test_fresh_and_migrated_entry_templates_have_the_same_columns() {
        let dir = tempfile::tempdir().unwrap();
        let fresh =
            crate::db::create_database(dir.path().join("fresh.db"), "pw".to_string()).unwrap();
        let migrated = setup_v15_db();
        migrate_v15_to_v16(&migrated).unwrap();

        assert_eq!(columns(&fresh).len(), 7);
        assert_eq!(columns(&fresh), columns(&migrated));
    }

    #[test]
    fn test_migrate_v15_to_v16_is_idempotent() {
        let db = setup_v15_db();
        migrate_v15_to_v16(&db).unwrap();
        migrate_v15_to_v16(&db).unwrap();
        assert_eq!(version(&db), 16);
    }

    #[test]
    fn test_migrate_v15_to_v16_rolls_back_after_statement_failure() {
        let db = setup_v15_db();
        // A trigger that aborts the version update makes the last statement fail.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER block_version BEFORE UPDATE ON schema_version
                 BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
            )
            .unwrap();

        let err = migrate_v15_to_v16(&db).unwrap_err();
        assert!(err.contains("Migration v15→v16 failed"), "got: {}", err);
        assert_eq!(version(&db), 15);
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'entry_templates'"
            ),
            0
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM db_settings WHERE key = 'min_reader_version'"
            ),
            1
        );
    }
}
