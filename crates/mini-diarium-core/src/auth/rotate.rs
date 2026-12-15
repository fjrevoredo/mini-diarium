//! Master-key rotation.
//!
//! Replaces the journal's master key with a fresh random key. Every value encrypted or keyed
//! with the master key is rewritten, every auth slot is re-wrapped for the new key, and the
//! master-key generation goes up by one, all in one SQLite transaction. Older snapshots keep
//! the previous key: they stay open for read-only inspection, and a full restore refuses
//! them (see `backup::restore`).
//!
//! Rewritten values (the encrypted inventory of `SCHEMA_VERSION` 16):
//!
//! | Table | Columns |
//! |---|---|
//! | `entries` | `title_encrypted`, `text_encrypted`, `entry_metadata_encrypted`, `preview_enc` |
//! | `tags` | `name_encrypted`, keyed `name_fingerprint` |
//! | `images` | `data`, `thumbnail_data`, keyed `fingerprint` |
//! | `attachments` | `data`, keyed `fingerprint` |
//! | `entry_attachments` | `name_encrypted` |
//! | `entry_templates` | `name_encrypted`, `body_encrypted` |
//! | `db_settings` | `require_all_auth_mac` (keyed), `master_key_generation` |
//! | `auth_slots` | `wrapped_key` of every slot |
//!
//! A new encrypted column must be added here, in `backup::store::verify_key_decrypts`, and
//! to the rotation tests.

#[cfg(test)]
use std::cell::{Cell, RefCell};

use rand_core::{OsRng, RngCore};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::auth::{AutoKeyMethod, KeypairMethod, PasswordMethod, PrivateKeyMethod};
use crate::crypto::cipher;
use crate::db::queries::db_settings::{
    get_db_setting_conn, set_db_setting_conn, write_require_all_auth_mac_conn,
    MASTER_KEY_GENERATION_KEY,
};
use crate::db::queries::with_write_transaction;
use crate::db::DatabaseConnection;

/// Fresh credential material for a rotation. Every value zeroizes on drop.
///
/// Every password slot needs `password`, and an auto (local-only) slot needs `auto_key`,
/// because each slot is re-wrapped for the new key. Keypair slots need only their stored
/// public key. At least one value must unwrap the current master key: that is the fresh
/// proof. `private_key` gives that proof on a journal without a password.
#[derive(Default)]
pub struct RotationMaterial {
    pub password: Option<Zeroizing<String>>,
    pub private_key: Option<Zeroizing<[u8; 32]>>,
    pub auto_key: Option<Zeroizing<[u8; 32]>>,
}

/// Result of a completed rotation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RotationReport {
    /// The master-key generation after the rotation.
    pub generation: u64,
    /// Number of auth slots re-wrapped for the new key.
    pub slots: usize,
}

/// Refusal when the given credentials do not prove the current master key.
pub const ERR_ROTATION_PROOF: &str = "The credentials do not unlock this journal";
/// Refusal when a password slot exists but no password was given.
pub const ERR_ROTATION_PASSWORD_REQUIRED: &str = "The journal password is required";
/// Refusal when an auto (local-only) slot exists but its device key is not available.
pub const ERR_ROTATION_AUTO_KEY_REQUIRED: &str = "The device key of this journal is not available";
/// Refusal when the set of auth slots differs from the one the rotation planned for.
const ERR_ROTATION_SLOTS_CHANGED: &str =
    "An authentication method changed during the rotation; nothing was written";

#[cfg(test)]
thread_local! {
    /// Test hook: fail the transaction after this many rewritten rows.
    static FAIL_AFTER_ROWS: Cell<Option<usize>> = const { Cell::new(None) };
}

#[cfg(test)]
fn fail_after_rows_for_tests(rows: Option<usize>) {
    FAIL_AFTER_ROWS.with(|c| c.set(rows));
}

#[cfg(test)]
type RotationHook = Box<dyn FnOnce()>;

#[cfg(test)]
thread_local! {
    /// Test hook: runs once after the slots are scanned and before the transaction opens.
    static AFTER_SCAN_HOOK: RefCell<Option<RotationHook>> = const { RefCell::new(None) };
}

#[cfg(test)]
fn after_scan_hook_for_tests(hook: impl FnOnce() + 'static) {
    AFTER_SCAN_HOOK.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

fn run_after_scan_hook() {
    #[cfg(test)]
    if let Some(hook) = AFTER_SCAN_HOOK.with(|h| h.borrow_mut().take()) {
        hook();
    }
}

/// Fails unless the stored auth slot ids are exactly the ones `rewraps` covers. A slot that
/// another handle added or removed since the scan would otherwise keep a wrap of the old
/// key (or be skipped), so the rotation aborts instead.
fn ensure_slot_set_unchanged(
    conn: &rusqlite::Connection,
    rewraps: &[SlotRewrap],
) -> Result<(), String> {
    let stored = ids(conn, "SELECT id FROM auth_slots ORDER BY id")?;
    let mut planned: Vec<i64> = rewraps.iter().map(|(id, _, _)| *id).collect();
    planned.sort_unstable();
    if stored != planned {
        return Err(ERR_ROTATION_SLOTS_CHANGED.to_string());
    }
    Ok(())
}

struct SlotRow {
    id: i64,
    slot_type: String,
    public_key: Option<Vec<u8>>,
    wrapped_key: Vec<u8>,
}

fn read_slots(db: &DatabaseConnection) -> Result<Vec<SlotRow>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, type, public_key, wrapped_key FROM auth_slots ORDER BY id ASC")
        .map_err(|e| format!("Failed to read auth slots: {}", e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(SlotRow {
                id: row.get(0)?,
                slot_type: row.get(1)?,
                public_key: row.get(2)?,
                wrapped_key: row.get(3)?,
            })
        })
        .map_err(|e| format!("Failed to read auth slots: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read auth slots: {}", e))?;
    Ok(rows)
}

fn is_session_key(db: &DatabaseConnection, unwrapped: &[u8]) -> bool {
    unwrapped.ct_eq(db.key().as_bytes()).into()
}

/// One slot's planned re-wrap: `(slot id, current wrapped bytes, new wrapped bytes)`.
type SlotRewrap = (i64, Vec<u8>, Vec<u8>);

/// Checks the material against every slot and builds each slot's new wrap. No write.
fn rewrap_slots(
    db: &DatabaseConnection,
    material: &RotationMaterial,
    new_key: &[u8; 32],
) -> Result<Vec<SlotRewrap>, String> {
    let slots = read_slots(db)?;
    if slots.is_empty() {
        return Err("No authentication method found".to_string());
    }
    // The proof key moves into a zeroize-on-drop method; no plain array holds it.
    let proof = material.private_key.as_ref().map(|k| {
        let mut method = PrivateKeyMethod {
            private_key: [0u8; 32],
        };
        method.private_key.copy_from_slice(&k[..]);
        method
    });
    let proof_public_key = proof.as_ref().map(PrivateKeyMethod::public_key);
    let mut proven = false;
    let mut private_key_matched = false;
    let mut rewraps = Vec::with_capacity(slots.len());

    for slot in slots {
        let new_wrap = match slot.slot_type.as_str() {
            "password" => {
                let password = material
                    .password
                    .as_ref()
                    .ok_or(ERR_ROTATION_PASSWORD_REQUIRED)?;
                let method = PasswordMethod::new(password.to_string());
                let unwrapped = method
                    .unwrap_master_key(&slot.wrapped_key)
                    .map_err(|_| "Incorrect password".to_string())?;
                if !is_session_key(db, &unwrapped.0) {
                    return Err("Incorrect password".to_string());
                }
                proven = true;
                method
                    .wrap_master_key(new_key)
                    .map_err(|e| format!("Failed to wrap master key: {}", e))?
            }
            "keypair" => {
                let public_key: [u8; 32] = slot
                    .public_key
                    .as_deref()
                    .and_then(|k| k.try_into().ok())
                    .ok_or("Invalid key file method")?;
                if let (Some(method), true) = (proof.as_ref(), proof_public_key == Some(public_key))
                {
                    let unwrapped = method
                        .unwrap_master_key(&slot.wrapped_key)
                        .map_err(|_| ERR_ROTATION_PROOF.to_string())?;
                    if !is_session_key(db, &unwrapped.0) {
                        return Err(ERR_ROTATION_PROOF.to_string());
                    }
                    proven = true;
                    private_key_matched = true;
                }
                KeypairMethod { public_key }
                    .wrap_master_key(new_key)
                    .map_err(|e| format!("Failed to wrap master key for keypair: {}", e))?
            }
            "auto" => {
                let auto_key = material
                    .auto_key
                    .as_ref()
                    .ok_or(ERR_ROTATION_AUTO_KEY_REQUIRED)?;
                let method = AutoKeyMethod {
                    auto_key_bytes: &auto_key[..],
                };
                let unwrapped = method
                    .unwrap_master_key(&slot.wrapped_key)
                    .map_err(|_| ERR_ROTATION_AUTO_KEY_REQUIRED.to_string())?;
                if !is_session_key(db, &unwrapped.0) {
                    return Err(ERR_ROTATION_AUTO_KEY_REQUIRED.to_string());
                }
                proven = true;
                method.wrap_master_key(new_key)?
            }
            _ => return Err("Unknown authentication method type".to_string()),
        };
        rewraps.push((slot.id, slot.wrapped_key, new_wrap));
    }

    if material.private_key.is_some() && !private_key_matched {
        return Err(ERR_ROTATION_PROOF.to_string());
    }
    if !proven {
        return Err(ERR_ROTATION_PROOF.to_string());
    }
    Ok(rewraps)
}

/// Rotates the master key. See the module documentation.
///
/// Order: refuse inside a caller's transaction; check the material against every slot and
/// build every new wrap (no write yet); generate the new key; then one transaction rewrites
/// the inventory, the policy MAC, every slot (compare-and-swap on its old bytes), the
/// generation, and deletes the v1/v2 `metadata` password rows. The session key is replaced
/// only after the commit. On any error nothing is written and the session keeps the old key.
pub fn rotate_master_key(
    db: &mut DatabaseConnection,
    material: RotationMaterial,
) -> Result<RotationReport, String> {
    if db.write_depth.get() != 0 || !db.conn().is_autocommit() {
        return Err("Master-key rotation cannot run inside another write".to_string());
    }
    let version = crate::db::read_schema_version(db)?;
    if version != crate::db::SCHEMA_VERSION {
        return Err("The journal must be at the current schema version".to_string());
    }

    let mut new_key_bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(new_key_bytes.as_mut());
    let new_key = cipher::Key::from_slice(new_key_bytes.as_ref()).ok_or("Invalid key size")?;

    let rewraps = rewrap_slots(db, &material, &new_key_bytes)?;
    drop(material);
    // The transaction's own check proves the stored generation equals the cached one before
    // anything is written, so the next generation derives from the cached value.
    let generation = db
        .master_key_generation
        .checked_add(1)
        .ok_or("Key generation overflow")?;
    run_after_scan_hook();

    let session: &DatabaseConnection = db;
    with_write_transaction(session, || {
        let conn = session.conn();
        ensure_slot_set_unchanged(conn, &rewraps)?;
        let mut rows = RowBudget::default();
        reencrypt_entries(conn, session.key(), &new_key, &mut rows)?;
        reencrypt_tags(conn, session.key(), &new_key, &mut rows)?;
        reencrypt_images(conn, session.key(), &new_key, &mut rows)?;
        reencrypt_attachments(conn, session.key(), &new_key, &mut rows)?;
        reencrypt_attachment_names(conn, session.key(), &new_key, &mut rows)?;
        reencrypt_templates(conn, session.key(), &new_key, &mut rows)?;

        if get_db_setting_conn(conn, "require_all_auth_mac").is_some() {
            write_require_all_auth_mac_conn(conn, &new_key_bytes)?;
        }
        for (slot_id, old_wrap, new_wrap) in &rewraps {
            let changed = conn
                .execute(
                    "UPDATE auth_slots SET wrapped_key = ?1 WHERE id = ?2 AND wrapped_key = ?3",
                    rusqlite::params![new_wrap, slot_id, old_wrap],
                )
                .map_err(|e| format!("Failed to update auth slot: {}", e))?;
            if changed != 1 {
                return Err(ERR_ROTATION_SLOTS_CHANGED.to_string());
            }
        }
        set_db_setting_conn(conn, MASTER_KEY_GENERATION_KEY, &generation.to_string())?;
        crate::db::schema::migrations::delete_legacy_metadata_rows(conn)
    })?;

    // Only after the commit: the stored key, wraps and generation now agree with these.
    db.encryption_key = new_key;
    db.master_key_generation = generation;
    Ok(RotationReport {
        generation,
        slots: rewraps.len(),
    })
}

/// Counts rewritten rows for the test failure hook.
#[derive(Default)]
struct RowBudget {
    done: usize,
}

impl RowBudget {
    fn tick(&mut self) -> Result<(), String> {
        self.done += 1;
        #[cfg(test)]
        if FAIL_AFTER_ROWS
            .with(Cell::get)
            .is_some_and(|limit| self.done > limit)
        {
            return Err("Injected rotation failure".to_string());
        }
        Ok(())
    }
}

fn reencrypt(
    old: &cipher::Key,
    new: &cipher::Key,
    ciphertext: &[u8],
    label: &str,
) -> Result<(Vec<u8>, Zeroizing<Vec<u8>>), String> {
    let plain = Zeroizing::new(
        cipher::decrypt(old, ciphertext).map_err(|_| format!("Failed to decrypt {}", label))?,
    );
    let rewritten =
        cipher::encrypt(new, &plain).map_err(|_| format!("Failed to encrypt {}", label))?;
    Ok((rewritten, plain))
}

fn reencrypt_opt(
    old: &cipher::Key,
    new: &cipher::Key,
    ciphertext: Option<Vec<u8>>,
    label: &str,
) -> Result<Option<Vec<u8>>, String> {
    ciphertext
        .map(|c| reencrypt(old, new, &c, label).map(|(r, _)| r))
        .transpose()
}

fn ids(conn: &rusqlite::Connection, sql: &str) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Rotation read failed: {}", e))?;
    let ids = stmt
        .query_map([], |row| row.get(0))
        .map_err(|e| format!("Rotation read failed: {}", e))?
        .collect::<Result<Vec<i64>, _>>()
        .map_err(|e| format!("Rotation read failed: {}", e))?;
    Ok(ids)
}

fn db_err(e: rusqlite::Error) -> String {
    format!("Rotation write failed: {}", e)
}

type EntryCiphertexts = (
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
);

fn reencrypt_entries(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    for id in ids(conn, "SELECT id FROM entries ORDER BY id")? {
        let (title, text, metadata, preview): EntryCiphertexts = conn
            .query_row(
                "SELECT title_encrypted, text_encrypted, entry_metadata_encrypted, preview_enc \
                 FROM entries WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(db_err)?;
        conn.execute(
            "UPDATE entries SET title_encrypted = ?1, text_encrypted = ?2, \
             entry_metadata_encrypted = ?3, preview_enc = ?4 WHERE id = ?5",
            rusqlite::params![
                reencrypt_opt(old, new, title, "entry title")?,
                reencrypt_opt(old, new, text, "entry text")?,
                reencrypt_opt(old, new, metadata, "entry metadata")?,
                reencrypt_opt(old, new, preview, "entry preview")?,
                id
            ],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

fn reencrypt_tags(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    // Two phases, so a new fingerprint never collides with an old one under UNIQUE.
    conn.execute("UPDATE tags SET name_fingerprint = 'rotating:' || id", [])
        .map_err(db_err)?;
    for id in ids(conn, "SELECT id FROM tags ORDER BY id")? {
        let name: Vec<u8> = conn
            .query_row("SELECT name_encrypted FROM tags WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .map_err(db_err)?;
        let (rewritten, plain) = reencrypt(old, new, &name, "tag name")?;
        let plain_name = std::str::from_utf8(&plain).map_err(|_| "Invalid tag name".to_string())?;
        let fingerprint = cipher::tag_name_fingerprint(new, plain_name);
        conn.execute(
            "UPDATE tags SET name_encrypted = ?1, name_fingerprint = ?2 WHERE id = ?3",
            rusqlite::params![rewritten, fingerprint, id],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

fn reencrypt_images(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    conn.execute("UPDATE images SET fingerprint = 'rotating:' || id", [])
        .map_err(db_err)?;
    for id in ids(conn, "SELECT id FROM images ORDER BY id")? {
        let (data, thumbnail): (Vec<u8>, Option<Vec<u8>>) = conn
            .query_row(
                "SELECT data, thumbnail_data FROM images WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_err)?;
        let (rewritten, plain) = reencrypt(old, new, &data, "image")?;
        let fingerprint = cipher::image_fingerprint(new, &plain);
        drop(plain);
        conn.execute(
            "UPDATE images SET data = ?1, thumbnail_data = ?2, fingerprint = ?3 WHERE id = ?4",
            rusqlite::params![
                rewritten,
                reencrypt_opt(old, new, thumbnail, "image thumbnail")?,
                fingerprint,
                id
            ],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

fn reencrypt_attachments(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    conn.execute("UPDATE attachments SET fingerprint = 'rotating:' || id", [])
        .map_err(db_err)?;
    for id in ids(conn, "SELECT id FROM attachments ORDER BY id")? {
        let data: Vec<u8> = conn
            .query_row("SELECT data FROM attachments WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .map_err(db_err)?;
        let (rewritten, plain) = reencrypt(old, new, &data, "attachment")?;
        let fingerprint = cipher::image_fingerprint(new, &plain);
        drop(plain);
        conn.execute(
            "UPDATE attachments SET data = ?1, fingerprint = ?2 WHERE id = ?3",
            rusqlite::params![rewritten, fingerprint, id],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

fn reencrypt_attachment_names(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    let links: Vec<(i64, i64)> = {
        let mut stmt = conn
            .prepare("SELECT entry_id, attachment_id FROM entry_attachments ORDER BY entry_id, attachment_id")
            .map_err(db_err)?;
        let links = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        links
    };
    for (entry_id, attachment_id) in links {
        let name: Vec<u8> = conn
            .query_row(
                "SELECT name_encrypted FROM entry_attachments \
                 WHERE entry_id = ?1 AND attachment_id = ?2",
                [entry_id, attachment_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let (rewritten, _) = reencrypt(old, new, &name, "attachment name")?;
        conn.execute(
            "UPDATE entry_attachments SET name_encrypted = ?1 \
             WHERE entry_id = ?2 AND attachment_id = ?3",
            rusqlite::params![rewritten, entry_id, attachment_id],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

fn reencrypt_templates(
    conn: &rusqlite::Connection,
    old: &cipher::Key,
    new: &cipher::Key,
    rows: &mut RowBudget,
) -> Result<(), String> {
    for id in ids(conn, "SELECT id FROM entry_templates ORDER BY id")? {
        let (name, body): (Option<Vec<u8>>, Vec<u8>) = conn
            .query_row(
                "SELECT name_encrypted, body_encrypted FROM entry_templates WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_err)?;
        let (body, _) = reencrypt(old, new, &body, "template body")?;
        conn.execute(
            "UPDATE entry_templates SET name_encrypted = ?1, body_encrypted = ?2 WHERE id = ?3",
            rusqlite::params![reencrypt_opt(old, new, name, "template name")?, body, id],
        )
        .map_err(db_err)?;
        rows.tick()?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "rotate_tests.rs"]
mod tests;
