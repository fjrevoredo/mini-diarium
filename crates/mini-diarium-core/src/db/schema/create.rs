use super::master_key::generate_master_key;
use super::{DatabaseConnection, SCHEMA_VERSION};
use rusqlite::Connection;

/// Opens a database file and enables foreign-key enforcement in one step.
///
/// **Always use this instead of `Connection::open` directly.** SQLite pragmas are
/// per-connection and are not persisted to the file, so every new connection must
/// have `PRAGMA foreign_keys = ON` applied before any statement runs. Without it,
/// all `ON DELETE CASCADE` and `ON DELETE RESTRICT` declarations are silently inert,
/// which causes orphan rows and breaks referential integrity.
pub(crate) fn open_connection<P: AsRef<std::path::Path>>(path: P) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("Failed to open database: {}", e))?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// Opens an existing database file **read-only**, with foreign-key enforcement.
///
/// The read-only counterpart of [`open_connection`], and the only sanctioned way to
/// inspect a file the caller must not modify — snapshot verification and snapshot
/// description both need to read a `backup-*.db` without touching it. Unlike
/// `Connection::open`, `SQLITE_OPEN_READ_ONLY` will not create a missing file, so a
/// vanished snapshot surfaces as an error instead of an empty database.
pub(crate) fn open_connection_readonly<P: AsRef<std::path::Path>>(
    path: P,
) -> Result<Connection, String> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Failed to open database read-only: {}", e))?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// Opens an in-memory database and enables foreign-key enforcement.
///
/// Use this in tests instead of `Connection::open_in_memory()` whenever the test
/// exercises foreign-key behavior (cascades, restrict checks).
#[cfg(test)]
pub(crate) fn open_connection_in_memory() -> Result<Connection, String> {
    let conn = Connection::open_in_memory()
        .map_err(|e| format!("Failed to open in-memory database: {}", e))?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// Enables foreign-key enforcement and `secure_delete` on an already-open connection.
///
/// Prefer [`open_connection`] / [`open_connection_in_memory`] over calling this
/// directly. Use this only when you receive a connection that was opened externally
/// and must be configured before use.
pub(crate) fn configure_connection(conn: &Connection) -> Result<(), String> {
    // `secure_delete` overwrites deleted and replaced content with zeros, so a re-wrapped
    // key slot or a deleted row does not stay readable in free pages of the file.
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;")
        .map_err(|e| format!("Failed to configure the connection: {}", e))
}

/// Creates a new encrypted diary database (schema v5)
///
/// Generates a random master key, wraps it with the password, and stores the
/// wrapped key in `auth_slots`. Entries are encrypted with the master key.
pub fn create_database<P: AsRef<std::path::Path>>(
    db_path: P,
    password: String,
) -> Result<DatabaseConnection, String> {
    create_with_password(
        db_path,
        password,
        crate::auth::password::PasswordMethod::wrap_master_key,
    )
}

/// Real, independently salted slots for on-disk fixtures that must reopen by password.
/// Tests of password creation and upgrades use the production constructor directly.
#[cfg(any(test, feature = "test-support"))]
pub fn test_password_journal(
    path: impl AsRef<std::path::Path>,
    password: &str,
) -> DatabaseConnection {
    create_with_password(
        path,
        password.to_owned(),
        crate::auth::password::PasswordMethod::wrap_master_key_for_tests,
    )
    .unwrap()
}

fn create_with_password(
    db_path: impl AsRef<std::path::Path>,
    password: String,
    wrap: impl FnOnce(&crate::auth::password::PasswordMethod, &[u8]) -> Result<Vec<u8>, String>,
) -> Result<DatabaseConnection, String> {
    let encryption_key = generate_master_key()?;

    let conn = open_connection(&db_path)?;

    create_schema(&conn)?;

    let method = crate::auth::password::PasswordMethod::new(password);
    let wrapped_key = wrap(&method, encryption_key.as_bytes())
        .map_err(|e| format!("Failed to wrap master key: {}", e))?;

    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO auth_slots (type, label, wrapped_key, created_at) VALUES ('password', 'Password', ?1, ?2)",
        rusqlite::params![&wrapped_key, &now],
    )
    .map_err(|e| format!("Failed to create password slot: {}", e))?;

    // A new journal starts at generation 0; reading it back after the first slot commits
    // would let a rotation by another handle in between pair this key with its generation.
    Ok(DatabaseConnection::new_with_generation(
        conn,
        encryption_key,
        0,
    ))
}

/// Creates a new encrypted diary database using a device-generated auto key.
///
/// The auto_key must be 32 random bytes generated by the caller.
/// It is stored externally (in config.json) and never inside the database.
pub fn create_database_auto<P: AsRef<std::path::Path>>(
    db_path: P,
    auto_key_bytes: &[u8; 32],
) -> Result<DatabaseConnection, String> {
    let encryption_key = generate_master_key()?;

    let conn = open_connection(db_path.as_ref())?;

    create_schema(&conn)?;

    let method = crate::auth::auto_key::AutoKeyMethod { auto_key_bytes };
    let wrapped_key = method
        .wrap_master_key(encryption_key.as_bytes())
        .map_err(|e| format!("Failed to wrap master key: {}", e))?;

    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO auth_slots (type, label, wrapped_key, created_at) VALUES ('auto', 'Local Key', ?1, ?2)",
        rusqlite::params![&wrapped_key, &now],
    )
    .map_err(|e| format!("Failed to create auto slot: {}", e))?;

    // A new journal starts at generation 0; reading it back after the first slot commits
    // would let a rotation by another handle in between pair this key with its generation.
    Ok(DatabaseConnection::new_with_generation(
        conn,
        encryption_key,
        0,
    ))
}

fn create_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        -- Schema version table
        CREATE TABLE IF NOT EXISTS schema_version (
            version INTEGER PRIMARY KEY
        );

        -- Metadata table (kept for backward compatibility with v1/v2 migrations)
        CREATE TABLE IF NOT EXISTS metadata (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        -- Entries table (encrypted data, multiple entries per day supported via AUTOINCREMENT id)
        CREATE TABLE IF NOT EXISTS entries (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            date TEXT NOT NULL,
            title_encrypted BLOB,
            text_encrypted BLOB,
            word_count INTEGER DEFAULT 0,
            date_created TEXT NOT NULL,
            date_updated TEXT NOT NULL,
            entry_metadata_encrypted BLOB,
            preview_enc BLOB,
            locked INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_entries_date ON entries(date);

        -- Search index: not implemented. A future search module should create its index here.
        -- Interface contract: see commands/search.rs for SearchResult and the search_entries command.

        -- Authentication slots (password, keypair, etc.)
        CREATE TABLE IF NOT EXISTS auth_slots (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            type        TEXT NOT NULL,
            label       TEXT NOT NULL,
            public_key  BLOB,
            wrapped_key BLOB NOT NULL,
            created_at  TEXT NOT NULL,
            last_used   TEXT
        );

        -- Key-value store for journal-level settings (require_all_auth, etc.)
        CREATE TABLE IF NOT EXISTS db_settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        -- Tags (encrypted name + HKDF-keyed fingerprint for dedup)
        CREATE TABLE IF NOT EXISTS tags (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            name_encrypted    BLOB    NOT NULL,
            name_fingerprint  TEXT    NOT NULL UNIQUE,
            created_at        TEXT    NOT NULL
        );

        -- Entry-tag associations
        CREATE TABLE IF NOT EXISTS entry_tags (
            entry_id  INTEGER NOT NULL,
            tag_id    INTEGER NOT NULL,
            PRIMARY KEY (entry_id, tag_id),
            FOREIGN KEY (entry_id) REFERENCES entries(id) ON DELETE CASCADE,
            FOREIGN KEY (tag_id)   REFERENCES tags(id)    ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_entry_tags_tag_id ON entry_tags(tag_id);

        -- Custom fonts (unencrypted BLOBs; font data is not sensitive)
        CREATE TABLE IF NOT EXISTS custom_fonts (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            family     TEXT NOT NULL,
            weight     TEXT NOT NULL CHECK(weight IN ('Regular','Bold')),
            data       BLOB NOT NULL,
            created_at TEXT NOT NULL,
            UNIQUE(family, weight)
        );

        -- Images: content-addressed encrypted store; one physical copy per unique image
        CREATE TABLE IF NOT EXISTS images (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            fingerprint       TEXT    NOT NULL UNIQUE,
            mime_type         TEXT    NOT NULL,
            data              BLOB    NOT NULL,
            created_at        TEXT    NOT NULL,
            thumbnail_data    BLOB,
            thumbnail_mime_type TEXT,
            width             INTEGER,
            height            INTEGER,
            byte_size         INTEGER,
            thumbnail_version INTEGER
        );

        -- Entry-image associations (reference counting via junction table)
        CREATE TABLE IF NOT EXISTS entry_images (
            entry_id  INTEGER NOT NULL,
            image_id  INTEGER NOT NULL,
            PRIMARY KEY (entry_id, image_id),
            FOREIGN KEY (entry_id) REFERENCES entries(id)  ON DELETE CASCADE,
            FOREIGN KEY (image_id) REFERENCES images(id)   ON DELETE RESTRICT
        );
        CREATE INDEX IF NOT EXISTS idx_entry_images_image_id ON entry_images(image_id);

        -- Attachments: content-addressed encrypted store for non-image files
        CREATE TABLE IF NOT EXISTS attachments (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            fingerprint TEXT    NOT NULL UNIQUE,
            mime_type   TEXT    NOT NULL,
            byte_size   INTEGER NOT NULL,
            data        BLOB    NOT NULL,
            created_at  TEXT    NOT NULL
        );

        -- Entry-attachment links; the (encrypted) file name is per entry.
        -- entry_id must not cascade: an older app that does not know attachments must not
        -- delete an entry that has files. Its delete fails instead.
        CREATE TABLE IF NOT EXISTS entry_attachments (
            entry_id       INTEGER NOT NULL,
            attachment_id  INTEGER NOT NULL,
            name_encrypted BLOB    NOT NULL,
            created_at     TEXT    NOT NULL,
            PRIMARY KEY (entry_id, attachment_id),
            FOREIGN KEY (entry_id)      REFERENCES entries(id)     ON DELETE RESTRICT,
            FOREIGN KEY (attachment_id) REFERENCES attachments(id) ON DELETE RESTRICT
        );
        CREATE INDEX IF NOT EXISTS idx_entry_attachments_attachment_id
            ON entry_attachments(attachment_id);

        -- Entry templates. Today: at most one row, kind 'heading_list' (the daily headings).
        -- Heading text can be private, so the body and the name are encrypted.
        CREATE TABLE IF NOT EXISTS entry_templates (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            kind           TEXT    NOT NULL,
            name_encrypted BLOB,
            body_encrypted BLOB    NOT NULL,
            position       INTEGER NOT NULL DEFAULT 0,
            created_at     TEXT    NOT NULL,
            updated_at     TEXT    NOT NULL
        );
        "#,
    )
    .map_err(|e| format!("Failed to create schema: {}", e))?;

    // No `min_reader_version` row: v16 is not additive-compatible (see
    // `migrations::v15_to_v16` and `compat.rs`), and fresh and migrated journals must agree.
    conn.execute(
        "INSERT OR REPLACE INTO schema_version (version) VALUES (?1)",
        [SCHEMA_VERSION],
    )
    .map_err(|e| format!("Failed to set schema version: {}", e))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::open_connection;

    #[test]
    fn test_secure_delete_scrubs_replaced_and_deleted_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scrub.db");
        let replaced = b"REPLACED-SLOT-BYTES-0123456789ABCDEF".to_vec();
        let deleted = b"DELETED-ROW-BYTES-0123456789ABCDEF".to_vec();
        {
            let conn = open_connection(&path).unwrap();
            let on: i64 = conn
                .query_row("PRAGMA secure_delete", [], |row| row.get(0))
                .unwrap();
            assert_eq!(on, 1);
            conn.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, v BLOB NOT NULL);")
                .unwrap();
            conn.execute("INSERT INTO t (id, v) VALUES (1, ?1)", [&replaced])
                .unwrap();
            conn.execute("INSERT INTO t (id, v) VALUES (2, ?1)", [&deleted])
                .unwrap();
            conn.execute("UPDATE t SET v = x'00' WHERE id = 1", [])
                .unwrap();
            conn.execute("DELETE FROM t WHERE id = 2", []).unwrap();
        }
        let file = std::fs::read(&path).unwrap();
        for needle in [&replaced, &deleted] {
            assert!(
                !file.windows(needle.len()).any(|w| w == needle.as_slice()),
                "old bytes stayed in the database file"
            );
        }
    }
}
