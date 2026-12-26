use crate::crypto::cipher;
use crate::db::schema::master_key::generate_master_key;
use crate::db::schema::DatabaseConnection;
use log::{debug, error, info};
use rusqlite;

/// Migration v2 → v3: Introduce wrapped master key.
///
/// Generates a random master key, re-encrypts all entries with it, wraps the
/// master key with the password, and stores it in `auth_slots`.
///
/// Consumes the v2 `DatabaseConnection` (with the old password-derived key) and
/// returns a new v3 `DatabaseConnection` (with the master key).
pub(crate) fn migrate_v2_to_v3(
    mut db: DatabaseConnection,
    backups_dir: &crate::backup::SafetyBackupsDir,
    password: String,
) -> Result<DatabaseConnection, String> {
    info!("Migration v2→v3: starting");

    // v2 journals predate the auth-slot model, so this takes the atomic `VACUUM INTO`
    // write without the master-key verification the modern engine applies.
    let backup_name = crate::backup::create_pre_v3_snapshot(&db, backups_dir)
        .map_err(|e| format!("Failed to create pre-migration backup: {}", e))?;
    info!("Migration v2→v3: backup created at {:?}", backup_name);

    let master_key = generate_master_key()?;

    db.conn
        .execute_batch("BEGIN IMMEDIATE TRANSACTION")
        .map_err(|e| format!("Failed to begin migration transaction: {}", e))?;

    let result = migrate_v2_to_v3_inner(&db, &master_key, password);

    match result {
        Ok(()) => {
            db.conn
                .execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit migration: {}", e))?;

            db.replace_key(master_key);
            info!("Migration v2→v3: complete");
            Ok(db)
        }
        Err(e) => {
            error!("Migration v2→v3: failed - {}", e);
            let _ = db.conn.execute_batch("ROLLBACK");
            Err(format!(
                "Migration v2→v3 failed (safety backup {:?}): {}\n\
                 \n\
                 RECOVERY: Restore from safety backup: {:?}",
                backup_name, e, backup_name
            ))
        }
    }
}

fn migrate_v2_to_v3_inner(
    db: &DatabaseConnection,
    master_key: &cipher::Key,
    password: String,
) -> Result<(), String> {
    let conn = &db.conn;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS auth_slots (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            type        TEXT NOT NULL,
            label       TEXT NOT NULL,
            public_key  BLOB,
            wrapped_key BLOB NOT NULL,
            created_at  TEXT NOT NULL,
            last_used   TEXT
        );",
    )
    .map_err(|e| format!("Failed to create auth_slots table: {}", e))?;

    let dates: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT date FROM entries ORDER BY date ASC")
            .map_err(|e| format!("Failed to prepare: {}", e))?;
        let result = stmt
            .query_map([], |row| row.get(0))
            .map_err(|e| format!("Failed to query: {}", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to collect dates: {}", e))?;
        result
    };

    let total = dates.len();

    for (i, date) in dates.iter().enumerate() {
        let (title_enc, text_enc): (Vec<u8>, Vec<u8>) = conn
            .query_row(
                "SELECT title_encrypted, text_encrypted FROM entries WHERE date = ?1",
                rusqlite::params![date],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| format!("Failed to read entry {}: {}", date, e))?;

        let title_plain = cipher::decrypt(db.key(), &title_enc)
            .map_err(|e| format!("Failed to decrypt title for {}: {}", date, e))?;
        let text_plain = cipher::decrypt(db.key(), &text_enc)
            .map_err(|e| format!("Failed to decrypt text for {}: {}", date, e))?;

        let new_title_enc = cipher::encrypt(master_key, &title_plain)
            .map_err(|e| format!("Failed to re-encrypt title for {}: {}", date, e))?;
        let new_text_enc = cipher::encrypt(master_key, &text_plain)
            .map_err(|e| format!("Failed to re-encrypt text for {}: {}", date, e))?;

        conn.execute(
            "UPDATE entries SET title_encrypted = ?1, text_encrypted = ?2 WHERE date = ?3",
            rusqlite::params![&new_title_enc, &new_text_enc, date],
        )
        .map_err(|e| format!("Failed to update entry {}: {}", date, e))?;

        if (i + 1) % 100 == 0 || (i + 1) == total {
            debug!("Migration v2→v3: re-encrypted {}/{} entries", i + 1, total);
        }
    }

    let method = crate::auth::password::PasswordMethod::new(password);
    let wrapped_key = method
        .wrap_master_key(master_key.as_bytes())
        .map_err(|e| format!("Failed to wrap master key: {}", e))?;

    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO auth_slots (type, label, wrapped_key, created_at) VALUES ('password', 'Password', ?1, ?2)",
        rusqlite::params![&wrapped_key, &now],
    )
    .map_err(|e| format!("Failed to insert password slot: {}", e))?;

    finish_v3_metadata(conn)?;

    Ok(())
}

/// Deletes the v1/v2 password rows, which are not needed after this step, and records
/// schema version 3.
fn finish_v3_metadata(conn: &rusqlite::Connection) -> Result<(), String> {
    super::delete_legacy_metadata_rows(conn)?;
    conn.execute("DELETE FROM schema_version", [])
        .map_err(|e| format!("Failed to clear schema version: {}", e))?;
    conn.execute("INSERT INTO schema_version (version) VALUES (3)", [])
        .map_err(|e| format!("Failed to update schema version: {}", e))?;
    Ok(())
}
