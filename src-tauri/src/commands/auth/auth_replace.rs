//! Password replacement through fresh proof of a registered key file (TODO-0165).
//!
//! The authority rule and the single-statement replacement live in core
//! (`mini_diarium_core::auth::replace_password_with_key_file`). This module owns the IPC
//! shape: input validation, the key-file extension allowlist, the session binding, and the
//! fail-closed read of the legacy `config.json` policy flag.

use log::info;
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use super::{with_same_session, with_unlocked_db, DiaryState, JournalRef};
use crate::commands::run_blocking;

/// Extensions the replacement picker and command accept (DEC-002). The unlock paths keep
/// their own, wider behaviour.
const KEY_FILE_EXTENSIONS: [&str; 2] = ["key", "txt"];

pub(crate) const ERR_KEY_FILE_EXTENSION: &str = "Key file must be a .key or .txt file";
pub(crate) const ERR_JOURNAL_CHANGED: &str =
    "The journal changed before the password was replaced. Try again.";

/// What a replacement request carries between the unlocked-session check and the write.
/// It holds no policy value: the policy is read again under the guard that writes.
pub(crate) struct KeyFileReplacement {
    session_id: u64,
    private_key: Zeroizing<[u8; 32]>,
    new_password: Zeroizing<String>,
}

/// Reads the legacy `config.json` policy flag of the journal the open session belongs to.
///
/// Call it only while the `db` guard is held: under that guard `state.db_path` is the open
/// session's database path, because every path change (journal switch, directory move)
/// locks the journal first. The journal is matched by that path, not by
/// `active_journal_id`. `Err` means the flag could not be established; callers refuse.
fn session_legacy_config_requires_all(state: &DiaryState) -> Result<bool, String> {
    let db_path = state.paths()?.db_path;
    crate::config::load_legacy_require_all_auth_for_db_path(&state.app_data_dir, &db_path)
}

fn has_allowed_extension(key_path: &str) -> bool {
    std::path::Path::new(key_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            KEY_FILE_EXTENSIONS
                .iter()
                .any(|allowed| e.eq_ignore_ascii_case(allowed))
        })
        .unwrap_or(false)
}

/// The identity of the open session. The command captures it on entry, before it queues the
/// blocking worker, so a session opened while the request waits is never the one written.
fn capture_session_id(state: &DiaryState) -> Result<u64, String> {
    with_unlocked_db(state, |db| Ok(db.session_id()))
}

/// Captures the session, then validates input and reads the key file.
#[cfg(test)]
pub(crate) fn prepare_key_file_replacement(
    key_path: &str,
    new_password: Zeroizing<String>,
    state: &DiaryState,
) -> Result<KeyFileReplacement, String> {
    let session_id = capture_session_id(state)?;
    prepare_key_file_replacement_for_session(session_id, key_path, new_password)
}

/// Validates input and reads the key file for an already captured session. Takes no lock.
fn prepare_key_file_replacement_for_session(
    session_id: u64,
    key_path: &str,
    new_password: Zeroizing<String>,
) -> Result<KeyFileReplacement, String> {
    if new_password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }
    if !has_allowed_extension(key_path) {
        return Err(ERR_KEY_FILE_EXTENSION.to_string());
    }
    let private_key = super::read_private_key_from_file(key_path)?;
    Ok(KeyFileReplacement {
        session_id,
        private_key,
        new_password,
    })
}

/// Applies a prepared replacement, only while the same session is still open.
///
/// The legacy policy flag is read inside the same guard, immediately before core authorizes
/// the replacement, so a `config.json` that changed or broke after the prepare step is seen.
pub(crate) fn commit_key_file_replacement(
    request: KeyFileReplacement,
    state: &DiaryState,
) -> Result<(), String> {
    let KeyFileReplacement {
        session_id,
        private_key,
        new_password,
    } = request;
    with_same_session(state, session_id, ERR_JOURNAL_CHANGED, move |db| {
        let legacy_config_requires_all = session_legacy_config_requires_all(state)
            .map_err(|_| crate::auth::ERR_KEY_FILE_REPLACEMENT_POLICY.to_string())?;
        crate::auth::replace_password_with_key_file(
            db,
            legacy_config_requires_all,
            private_key,
            &new_password,
        )
    })?;
    // Fixed text only: no path, slot label, or key material.
    info!("Password replaced with key-file proof");
    Ok(())
}

/// Prepares and commits a replacement bound to `session_id`, captured by the caller before
/// any queued or slow work.
pub(crate) fn replace_password_with_key_file_inner(
    session_id: u64,
    key_path: &str,
    new_password: Zeroizing<String>,
    state: &DiaryState,
) -> Result<(), String> {
    let request = prepare_key_file_replacement_for_session(session_id, key_path, new_password)?;
    commit_key_file_replacement(request, state)
}

/// Sets a new password after fresh proof of a key file registered on the open journal.
///
/// Refused while all authentication methods are required, or while that policy cannot be
/// read. `async`: the key-file read and the Argon2 wrap run on the blocking pool, off the
/// WebView event thread (see [`run_blocking`]). The wrap runs under the journal mutex, like
/// `change_password`.
#[tauri::command]
pub async fn replace_password_with_key_file(
    key_path: String,
    new_password: String,
    app: AppHandle,
) -> Result<(), String> {
    let new_password = Zeroizing::new(new_password);
    let session_id = capture_session_id(&app.state::<DiaryState>())?;
    run_blocking(app, move |app| {
        replace_password_with_key_file_inner(
            session_id,
            &key_path,
            new_password,
            &app.state::<DiaryState>(),
        )
    })
    .await
}

/// Reads the policy and the slots under one guard. An unreadable legacy flag reads as
/// "not available".
pub(crate) fn can_replace_password_with_key_file_inner<'a>(
    journal: impl Into<JournalRef<'a>>,
) -> Result<bool, String> {
    let state = journal.into();
    with_unlocked_db(state, |db| {
        match session_legacy_config_requires_all(&state) {
            Ok(legacy) => crate::auth::can_replace_password_with_key_file(db, legacy),
            Err(_) => Ok(false),
        }
    })
}

/// Whether the open session can offer password replacement with a key file. Read-only.
#[tauri::command]
pub async fn can_replace_password_with_key_file(app: AppHandle) -> Result<bool, String> {
    super::super::run_journal_command(app, move |journal| {
        can_replace_password_with_key_file_inner(journal)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::*;
    use crate::db::{create_database, open_database};

    struct Setup {
        fixture: TestFixture,
        state: DiaryState,
        db_path: std::path::PathBuf,
        backups_dir: std::path::PathBuf,
        key_path: String,
    }

    fn write_config(state: &DiaryState, db_path: &std::path::Path, legacy: Option<bool>) {
        std::fs::create_dir_all(&state.app_data_dir).unwrap();
        let journal = crate::config::JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: "j1".to_string(),
            name: "Journal".to_string(),
            path: db_path.parent().unwrap().to_str().unwrap().to_string(),
            auto_key: None,
            db_filename: None,
            require_all_auth: legacy,
        };
        crate::config::save_journals(&state.app_data_dir, &[journal], "j1").unwrap();
    }

    /// An unlocked password journal ("old-pass") with one registered key file on disk.
    fn setup(name: &str) -> Setup {
        let (fixture, state, db_path, backups_dir) = make_state(name);
        write_config(&state, &db_path, None);
        let db = create_database(&db_path, "old-pass".to_string()).unwrap();
        let kp = crate::auth::generate_keypair().unwrap();
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&hex::decode(&kp.public_key_hex).unwrap());
        crate::auth::add_keypair_slot(&db, "Key", public_key).unwrap();
        let key_file = fixture.path().join("registered.key");
        std::fs::write(&key_file, format!("  {}\n", kp.private_key_hex)).unwrap();
        *state.db.lock().unwrap() = Some(db);
        Setup {
            key_path: key_file.to_str().unwrap().to_string(),
            fixture,
            state,
            db_path,
            backups_dir,
        }
    }

    fn run(s: &Setup, key_path: &str, new_password: &str) -> Result<(), String> {
        let request =
            prepare_key_file_replacement(key_path, Zeroizing::new(new_password.into()), &s.state)?;
        commit_key_file_replacement(request, &s.state)
    }

    fn slot_ids_and_types(s: &Setup) -> Vec<(i64, String, Option<String>)> {
        with_unlocked_db(&s.state, |db| {
            Ok(crate::db::list_auth_slots(db)?
                .into_iter()
                .map(|m| (m.id, m.slot_type, m.last_used))
                .collect())
        })
        .unwrap()
    }

    /// Locks the session and checks that the old password still opens the journal.
    fn assert_old_password_kept(s: &Setup) {
        s.state.db.lock().unwrap().take();
        assert!(
            open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).is_ok(),
            "a refused replacement must keep the old password"
        );
    }

    fn assert_refused(s: &Setup, key_path: &str, new_password: &str, expected: &str) {
        let before = slot_ids_and_types(s);
        let err = run(s, key_path, new_password).unwrap_err();
        assert!(err.contains(expected), "expected {expected:?}, got {err:?}");
        assert_eq!(before, slot_ids_and_types(s));
        assert_old_password_kept(s);
    }

    #[test]
    fn test_replace_password_with_key_file_command_success() {
        let s = setup("replace_ok");
        assert_eq!(can_replace_password_with_key_file_inner(&s.state), Ok(true));
        run(&s, &s.key_path, "new-pass").unwrap();
        s.state.db.lock().unwrap().take();
        assert!(open_database(&s.db_path, "new-pass".to_string(), &s.backups_dir).is_ok());
        assert!(open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).is_err());
        let key = super::super::read_private_key_from_file(&s.key_path).unwrap();
        assert!(crate::db::open_database_with_keypair(&s.db_path, *key, &s.backups_dir).is_ok());
    }

    #[test]
    fn test_replace_password_requires_unlocked_journal() {
        let s = setup("replace_locked");
        s.state.db.lock().unwrap().take();
        let err = run(&s, &s.key_path, "new-pass").unwrap_err();
        assert_eq!(err, "Journal must be unlocked");
        assert!(can_replace_password_with_key_file_inner(&s.state).is_err());
        assert!(open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).is_ok());
    }

    /// A request prepared against one session must not apply to a later one, even for the
    /// same journal file (lock and reopen) or after a switch to another journal.
    #[test]
    fn test_replace_password_rejects_stale_session_after_reopen() {
        let s = setup("replace_stale_reopen");
        let request =
            prepare_key_file_replacement(&s.key_path, Zeroizing::new("new-pass".into()), &s.state)
                .unwrap();
        s.state.db.lock().unwrap().take();
        let reopened = open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).unwrap();
        *s.state.db.lock().unwrap() = Some(reopened);

        let err = commit_key_file_replacement(request, &s.state).unwrap_err();
        assert_eq!(err, ERR_JOURNAL_CHANGED);
        assert_old_password_kept(&s);
    }

    /// The session is captured when the command starts. A reopen while the worker is still
    /// queued, before the key file is read, must not let the request write the new session,
    /// even though the same key file is registered there.
    #[test]
    fn test_replace_password_binds_to_session_captured_before_queueing() {
        let s = setup("replace_stale_queued");
        let session_id = capture_session_id(&s.state).unwrap();
        s.state.db.lock().unwrap().take();
        let reopened = open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).unwrap();
        *s.state.db.lock().unwrap() = Some(reopened);

        let err = replace_password_with_key_file_inner(
            session_id,
            &s.key_path,
            Zeroizing::new("new-pass".into()),
            &s.state,
        )
        .unwrap_err();
        assert_eq!(err, ERR_JOURNAL_CHANGED);
        assert_old_password_kept(&s);
    }

    #[test]
    fn test_replace_password_rejects_stale_session_after_journal_switch() {
        let s = setup("replace_stale_switch");
        let request =
            prepare_key_file_replacement(&s.key_path, Zeroizing::new("new-pass".into()), &s.state)
                .unwrap();
        let other_path = s.fixture.path().join("other.db");
        let other = create_database(&other_path, "other-pass".to_string()).unwrap();
        *s.state.db.lock().unwrap() = Some(other);

        let err = commit_key_file_replacement(request, &s.state).unwrap_err();
        assert_eq!(err, ERR_JOURNAL_CHANGED);
        s.state.db.lock().unwrap().take();
        assert!(open_database(&other_path, "other-pass".to_string(), &s.backups_dir).is_ok());
        assert!(open_database(&s.db_path, "old-pass".to_string(), &s.backups_dir).is_ok());
    }

    #[test]
    fn test_replace_password_rejects_require_all_auth_enabled() {
        let s = setup("replace_require_all");
        with_unlocked_db(&s.state, |db| {
            crate::db::set_db_setting(db, "require_all_auth", "true")?;
            crate::db::write_require_all_auth_mac(db)
        })
        .unwrap();
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        assert_refused(
            &s,
            &s.key_path,
            "new-pass",
            crate::auth::ERR_KEY_FILE_REPLACEMENT_POLICY,
        );
    }

    /// The explicit disable through the production toggle is the allowed case (DEC-001). The
    /// toggle also clears a legacy `config.json` flag.
    #[test]
    fn test_replace_password_allowed_after_explicit_require_all_disable() {
        let s = setup("replace_after_disable");
        write_config(&s.state, &s.db_path, Some(true));
        super::super::set_require_all_auth_inner(true, &s.state).unwrap();
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );

        super::super::set_require_all_auth_inner(false, &s.state).unwrap();
        assert_eq!(can_replace_password_with_key_file_inner(&s.state), Ok(true));
        run(&s, &s.key_path, "new-pass").unwrap();
        s.state.db.lock().unwrap().take();
        assert!(open_database(&s.db_path, "new-pass".to_string(), &s.backups_dir).is_ok());
    }

    /// The legacy flag is read again under the committing guard: a config that breaks or
    /// turns the flag on after the prepare step refuses the replacement.
    #[test]
    fn test_replace_password_rereads_config_at_commit() {
        let s = setup("replace_config_changes");
        let prepare = || {
            prepare_key_file_replacement(&s.key_path, Zeroizing::new("new-pass".into()), &s.state)
                .unwrap()
        };
        let policy = crate::auth::ERR_KEY_FILE_REPLACEMENT_POLICY;

        let request = prepare();
        std::fs::write(s.state.app_data_dir.join("config.json"), "{ broken").unwrap();
        let err = commit_key_file_replacement(request, &s.state).unwrap_err();
        assert!(err.contains(policy), "got {err:?}");

        // Remove the intentionally corrupted file before re-seeding a valid config fixture.
        std::fs::remove_file(s.state.app_data_dir.join("config.json")).unwrap();
        write_config(&s.state, &s.db_path, None);
        let request = prepare();
        write_config(&s.state, &s.db_path, Some(true));
        let err = commit_key_file_replacement(request, &s.state).unwrap_err();
        assert!(err.contains(policy), "got {err:?}");

        assert_old_password_kept(&s);
    }

    /// The flag comes from the journal whose database the session has open, not from the
    /// journal that `active_journal_id` names.
    #[test]
    fn test_replace_password_reads_flag_of_the_session_journal() {
        let s = setup("replace_other_journal");
        let session_dir = s.db_path.parent().unwrap().to_str().unwrap().to_string();
        let journal = |id: &str, file: &str, flag: bool| crate::config::JournalConfig {
            backups_folder: None,
            user_backups_dir: None,
            user_backups_enabled: None,
            id: id.to_string(),
            name: id.to_string(),
            path: session_dir.clone(),
            auto_key: None,
            db_filename: Some(file.to_string()),
            require_all_auth: Some(flag),
        };
        let save = |journals: &[crate::config::JournalConfig]| {
            crate::config::save_journals(&s.state.app_data_dir, journals, "j2").unwrap()
        };
        let policy = crate::auth::ERR_KEY_FILE_REPLACEMENT_POLICY;

        // The active journal has the flag off; the session's journal has it on.
        save(&[
            journal("j1", "diary.db", true),
            journal("j2", "other.db", false),
        ]);
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        assert!(run(&s, &s.key_path, "new-pass")
            .unwrap_err()
            .contains(policy));

        // Only the other journal is listed: the session's journal is unknown and refuses.
        save(&[journal("j2", "other.db", false)]);
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        assert!(run(&s, &s.key_path, "new-pass")
            .unwrap_err()
            .contains(policy));

        // The active journal has the flag on; the session's journal has it off: allowed.
        save(&[
            journal("j1", "diary.db", false),
            journal("j2", "other.db", true),
        ]);
        assert_eq!(can_replace_password_with_key_file_inner(&s.state), Ok(true));
        run(&s, &s.key_path, "new-pass").unwrap();
    }

    #[test]
    fn test_replace_password_refuses_legacy_config_flag_and_unreadable_config() {
        let s = setup("replace_legacy_flag");
        write_config(&s.state, &s.db_path, Some(true));
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        let policy = crate::auth::ERR_KEY_FILE_REPLACEMENT_POLICY;
        assert!(run(&s, &s.key_path, "new-pass")
            .unwrap_err()
            .contains(policy));

        std::fs::write(s.state.app_data_dir.join("config.json"), "{ broken").unwrap();
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        assert!(run(&s, &s.key_path, "new-pass")
            .unwrap_err()
            .contains(policy));

        std::fs::remove_file(s.state.app_data_dir.join("config.json")).unwrap();
        assert_refused(&s, &s.key_path, "new-pass", policy);
    }

    #[test]
    fn test_replace_password_rejects_empty_password() {
        let s = setup("replace_empty_pw");
        assert_refused(&s, &s.key_path, "", "Password cannot be empty");
    }

    #[test]
    fn test_replace_password_rejects_journal_without_password_slot() {
        let s = setup("replace_no_pw_slot");
        with_unlocked_db(&s.state, |db| {
            let (id, _) = crate::db::get_password_slot(db)?.unwrap();
            crate::db::delete_auth_slot(db, id)
        })
        .unwrap();
        assert_eq!(
            can_replace_password_with_key_file_inner(&s.state),
            Ok(false)
        );
        let err = run(&s, &s.key_path, "new-pass").unwrap_err();
        assert!(err.contains("No password auth method found"), "got {err:?}");
    }

    #[test]
    fn test_replace_password_rejects_bad_key_files() {
        let s = setup("replace_bad_keys");
        let dir = s.fixture.path();
        let write = |name: &str, contents: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, contents).unwrap();
            p.to_str().unwrap().to_string()
        };
        let missing = dir.join("missing.key").to_str().unwrap().to_string();
        let oversized = write("big.key", &vec![b'a'; 1025]);
        let malformed = write("bad.key", b"not hex at all");
        let short = write("short.txt", b"abcd");
        let unregistered = write("other.key", &[b'1'; 64]);
        let unsupported = write("key.pem", std::fs::read(&s.key_path).unwrap().as_slice());
        let unreadable = dir.to_str().unwrap().to_string() + "/folder.key";
        std::fs::create_dir(&unreadable).unwrap();

        let cases: [(&str, &str); 7] = [
            (&missing, "Failed to read key file"),
            (&unreadable, "Failed to read key file"),
            (&oversized, "the file is too large"),
            (&malformed, "expected hex-encoded private key"),
            (&short, "expected 32-byte"),
            (&unsupported, ERR_KEY_FILE_EXTENSION),
            (&unregistered, crate::auth::ERR_KEY_FILE_NOT_ACCEPTED),
        ];
        let before = slot_ids_and_types(&s);
        for (path, expected) in cases {
            let err = run(&s, path, "new-pass").unwrap_err();
            assert!(
                err.contains(expected),
                "{path}: expected {expected:?}, got {err:?}"
            );
        }
        assert_eq!(before, slot_ids_and_types(&s));
        assert_old_password_kept(&s);
    }

    /// The shared reader keeps the unlock format: hex, whitespace trimmed, exactly 32 bytes.
    #[test]
    fn test_read_private_key_from_file_limits() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str, contents: &[u8]| {
            let p = dir.path().join(name);
            std::fs::write(&p, contents).unwrap();
            p.to_str().unwrap().to_string()
        };
        let read = super::super::read_private_key_from_file;

        let padded = format!("\r\n\t {}  \n", "ab".repeat(32));
        assert_eq!(
            *read(&path("ok.key", padded.as_bytes())).unwrap(),
            [0xab; 32]
        );
        // Exactly at the cap is fine; one byte over is refused before parsing.
        let at_cap = format!("{}{}", "cd".repeat(32), " ".repeat(1024 - 64));
        assert_eq!(
            *read(&path("cap.key", at_cap.as_bytes())).unwrap(),
            [0xcd; 32]
        );
        let over_cap = format!("{}{}", "cd".repeat(32), " ".repeat(1025 - 64));
        assert!(read(&path("over.key", over_cap.as_bytes()))
            .unwrap_err()
            .contains("too large"));
        assert!(read(&path("odd.key", b"abc"))
            .unwrap_err()
            .contains("hex-encoded"));
        assert!(read(&path(
            "inner.key",
            format!("{} {}", "ab".repeat(16), "ab".repeat(16)).as_bytes()
        ))
        .unwrap_err()
        .contains("hex-encoded"));
        assert!(read(&path("long.key", "ab".repeat(33).as_bytes()))
            .unwrap_err()
            .contains("32-byte"));
        assert!(read(&path("utf.key", &[0xff, 0xfe]))
            .unwrap_err()
            .contains("hex-encoded"));
    }
}
