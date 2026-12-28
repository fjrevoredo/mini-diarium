# Backend (src-tauri/) — Mini Diarium

> Security rules, commands and cross-cutting conventions: [root AGENTS.md](../AGENTS.md).
> For durable backend rules, use [Rust best practices](../docs/best-practices/RUST_BEST_PRACTICES.md) and [Tauri best practices](../docs/best-practices/TAURI_BEST_PRACTICES.md) before changing commands, auth policy, migrations, encrypted storage, IPC, or WebView security.

## Workspace layout

The backend is a Cargo **workspace** (root `Cargo.toml`). Three members make the app, layered
bottom-up: `mini-diarium-crypto` (base) → `mini-diarium-core` (depends on crypto) →
`mini-diarium` (app, depends on core):

- **App crate — `src-tauri/`** (`mini-diarium`): the Tauri commands (`commands/*`), native menu, OS shell, WebView security, and window/screen-lock listeners. Depends on the core crate; `lib.rs` re-exports its modules (`pub use mini_diarium_core::{auth, backup, config, crypto, db, export, import, plugin, search};`) so `crate::db::…`-style paths in `commands/*` resolve. **As of open-core M2 (TODO-0077), `commands/*` reach core only through its curated façade** — the module roots (`db`, `auth`, `export`, `import`, `plugin`) re-export the curated API and seal their internals to `pub(crate)`. Do **not** reintroduce `crate::db::queries::…` / `crate::db::schema::…` / `db.conn()` / `db.key()` — **or a raw `rusqlite::Connection`** — in `commands/*`; use the façade names (e.g. `crate::db::insert_entry_with_images`, `crate::auth::add_password_slot`, `crate::db::peek_auth_slot_types`). The app crate **no longer depends on `rusqlite` at all** (bundled SQLite arrives transitively through the core crate), so a direct driver call is now a compile error rather than a convention violation. The raw entry-row primitives `db::insert_entry` / `db::update_entry` (no lock check, no image links) are exported only with core's `test-support` feature, which the app enables only as a dev-dependency; only a non-test build (`cargo build --workspace`, CI "Build Tauri app") enforces that gate — `cargo test` and `cargo clippy --all-targets` unify `test-support` into core, so a production call to a gated name still compiles there. Two greps must stay empty: `rg "rusqlite" src-tauri/src` and `rg "db::queries::|db::schema::|\.conn\(\)|\.key\(\)" src-tauri/src`. The surface is documented in [`crates/mini-diarium-core/API.md`](../crates/mini-diarium-core/API.md), which is explicitly **pre-1.0 and internal** — see its "Contract & compatibility" section for the error/serde/handle rules that come with it.
- **Core crate — `crates/mini-diarium-core/`** (`mini-diarium-core`): the Tauri-free **SQLite** business layer — db, import/export, plugins, backup, config, search. **Zero `tauri::` references.** It **depends on `mini-diarium-crypto` and re-exports** its `crypto`/`auth` modules, so `mini_diarium_core::crypto::…` / `…::auth::…` (and the app-crate shim) still resolve. Consumable by a future separate product and eventually WASM (see [`docs/OPEN_CORE_STRATEGY.md`](../docs/OPEN_CORE_STRATEGY.md)). Its curated public surface is documented in [`API.md`](../crates/mini-diarium-core/API.md) (pre-1.0, internal until open-core M4 decides distribution); everything else is `pub(crate)`/private. Its version is intentionally decoupled from the app version.
- **Crypto crate — `crates/mini-diarium-crypto/`** (`mini-diarium-crypto`): the reusable, **`rusqlite`-free** cryptographic base — AES-256-GCM cipher, Argon2id password hashing, and the X25519/HKDF master-key wrapping (`crypto/` + the pure `auth/` methods and their `SecretBytes`/`KeypairFiles` value types). Carved out in open-core **M3a (TODO-0082)** so the universal cryptographic code compiles without the desktop SQLite binding in its dependency graph, keeping the WASM door open. Acceptance invariant: `cargo tree -p mini-diarium-crypto` shows **no `rusqlite`**. Surface documented in [`crates/mini-diarium-crypto/API.md`](../crates/mini-diarium-crypto/API.md). The db-coupled pieces (`AuthMethodInfo`, `add_password_slot`/`add_keypair_slot`, the encrypted-row format) stay in the core crate.
- **Benchmark crate — `crates/fenmark-bench/`**: not part of the app. It uses only the core crate, because `scripts/benchmark-pair.mjs` also builds it in old releases. Its dependency on core is a dev-dependency, so that `test-support` cannot reach the app build. See [`benchmarks/AGENTS.md`](../benchmarks/AGENTS.md).

`Cargo.lock` and `target/` live at the repo root. Run all backend tests with `cargo test --workspace` (**not** `--manifest-path src-tauri/Cargo.toml`, which skips the core and crypto crates' tests).

## Key Modules

### App crate (`src-tauri/src/`)

| Path | Purpose |
|------|---------|
| `commands/` | One module per command group, all registered via `generate_handler![]` in `lib.rs`. Handlers delegate to the core crate. Typed frontend wrappers: `src/lib/tauri/`, one file per group. |
| `webview_security/` | Platform WebView handlers that block external HTTP(S) at the OS level |
| `menu.rs` | Native menu builder (Preferences + Quit only, plus the macOS `PredefinedMenuItem` Edit/Window submenus) and the `menu-preferences` event emitter |
| `screen_lock.rs` | OS session-lock listener → auto-lock trigger |
| `spellcheck.rs` | Dictionary-language resolution + the Linux-only WebView enablement (see Gotcha #9) |
| `log_capture.rs` | Bounded in-memory ring buffer of recent log records, feeding the debug dump (see Gotcha #10) |
| `sync_detect.rs` | Cloud-sync-folder heuristics for the debug dump; returns a tool name, never a path |

### Core crate (`crates/mini-diarium-core/src/`)

| Path | Purpose |
|------|---------|
| `db/schema/` | DB connection helpers (`open_connection*`), DDL, and schema migrations via `apply_pending` |
| `db/queries/` | Encrypted-row assembly / SQL binding (desktop adapter). The field codec (`encrypt_for_storage`, `decrypt_utf8`, `decrypt_bytes`) now lives in the crypto crate's `format` module (M3b / TODO-0083); `mod.rs` re-exports it under the historical names so call sites are unchanged |
| `auth/` | Composed slot ops (`add_password_slot`/`add_keypair_slot`) + `AuthMethodInfo` DTO, the password-slot format upgrade (`upgrade.rs`), and master-key rotation (`rotate.rs`). Re-exports the pure auth methods from the `mini-diarium-crypto` crate (see below). |
| `import/` | Built-in diary format parsers (Mini Diary, Day One, jrnl) |
| `export/` | JSON and Markdown export writers |
| `plugin/` | Plugin trait, registry, Rhai script loader and sandbox |
| `backup/` | Encrypted-journal snapshots: `policy.rs` (pure retention/dedup decisions — no I/O, no clock), `store.rs` (the only `std::fs` in the subsystem: `VACUUM INTO`, fsync, atomic rename, verification, naming), `manifest.rs` (the plaintext `manifest.json` sidecar + adoption of pre-upgrade files), `mod.rs` (orchestration), `external/` (user backups in a folder that the user selected: local catalog and outbox, copy, folder change), `recovery.rs` (a backup file becomes a new journal), `failure.rs` (the last failed user backup, in app data). See Gotcha #11 |
| `config.rs` | `JournalConfig`/`JournalInfo` and `config.json` handling |

### Crypto crate (`crates/mini-diarium-crypto/src/`)

`rusqlite`-free; re-exported by the core crate as `crypto`/`auth`.

| Path | Purpose |
|------|---------|
| `crypto/cipher.rs` | AES-256-GCM encrypt/decrypt + keyed HKDF-SHA256 fingerprints (`tag_name_fingerprint`, `image_fingerprint`) |
| `crypto/password.rs` | Argon2id password hashing (`hash_password`, `verify_password`, `derive_key_from_phc_hash`, `generate_salt`) and the password-slot v2 KDF (`derive_password_slot_key_v2`, `KdfParams`, `phc_within_bounds`) |
| `format.rs` | At-rest encrypted-row field codec (`encrypt_for_storage`, `decrypt_utf8`, `decrypt_bytes`) — thin `cipher`-backed wrapper, re-exported by core as `format` (M3b / TODO-0083) |
| `auth/password.rs` | `PasswordMethod` — master-key wrap (password-slot format v2) / unwrap (v2 and the original layout) via Argon2id + HKDF-SHA256 + AES-256-GCM |
| `auth/keypair.rs` | `KeypairMethod`/`PrivateKeyMethod` — X25519 ECIES wrap/unwrap; `generate_keypair`, `derive_public_key` |
| `auth/auto_key.rs` | `AutoKeyMethod` — device-bound 32-byte key wrap/unwrap (no KDF) |
| `auth/mod.rs` | `SecretBytes` (zeroize-on-drop) + `KeypairFiles` value types; re-exports the method types |

## Conventions

### Command Pattern

```rust
#[tauri::command]
pub fn my_command(arg: String, state: State<DiaryState>) -> Result<ReturnType, String> {
    with_unlocked_db(&state, |db| {
        // ... business logic
        Ok(result)
    })
}
```

`with_unlocked_db` acquires the DB lock and checks that the journal is unlocked, returning canonical error strings (`"Journal state lock failed"` / `"Journal must be unlocked"`). Use it for any command that only needs the DB connection. For commands that also access other `DiaryState` fields (e.g. `app_data_dir`, `db_path`) alongside the DB lock, open-code the preamble to avoid restructuring the borrow.

All commands return `Result<T, String>`. Register in both `commands/mod.rs` and `generate_handler![]` in `lib.rs`.

A command that handles multi-megabyte data is `async` and runs its command core through `commands::run_blocking`, because on Windows a synchronous command blocks the WebView2 event thread. A command that releases the DB mutex and takes it again re-checks the connection's `session_id()` with `with_same_session`, never only the path (TODO-0134; see [Tauri best practices](../docs/best-practices/TAURI_BEST_PRACTICES.md) "Keep Heavy Work Off The Event Thread"). A command that takes `db` or `backup_ops` is never synchronous, because an import holds the journal for minutes; use `run_journal_command` when its ids belong to the open journal.

For command design rules that should not regress, see:

- [Tauri best practices](../docs/best-practices/TAURI_BEST_PRACTICES.md) for command registration, IPC validation, mapped error strings, and testable command cores.
- [Rust best practices](../docs/best-practices/RUST_BEST_PRACTICES.md) for backend-owned invariants, lock scope, encrypted row helpers, migrations, and compatibility shims.

**Two delete commands, plus a read-only content check — use the right one:**

Editor commands require the decimal `session` from `editor_session`. Use `EditorSession::access` for operations on editor entry IDs so verification and database access share one guard. Paths and numeric entry IDs can repeat across journals.

- `save_entry` must use `save_editor_entry` so the stored content and attachments are checked inside the write transaction. `ProtectedClear` keeps the original row. Only `Saved` acknowledges the new payload.
- `delete_entry_if_empty(id, title, text, session)` — soft delete: only removes the entry if both the incoming `title`/`text` arguments **and** the entry's currently-persisted on-disk row are blank (TODO-0104 added the on-disk check; previously it trusted the incoming arguments alone). Returns `bool`. Used by the editor on blur/navigation to silently clean up orphaned blank entries — this on-disk check is the safety net that protects paths which can never show a confirm dialog (auto-lock, `beforeunload`/app close).
- `delete_entry(id, session)` — hard delete: unconditional removal, returns an error if the entry is not found. Used for explicit user-initiated "delete entry" actions, and by the frontend's entry-persistence consent-gate guard (TODO-0104) after the user confirms an in-app dialog.
- `entry_has_content(id, session)` — read-only: returns whether the entry's on-disk row currently holds real content, without mutating anything. Lets the frontend guard decide whether to show the consent dialog before calling `delete_entry`, using the same on-disk truth `delete_entry_if_empty` checks — not the frontend's in-memory copy, which can be stale.

### Error Handling

- `Result<T, String>` — map errors with `.map_err(|e| format!(...))`.
- All commands that access entries must ensure the journal is unlocked. Use `with_unlocked_db` (canonical error strings: `"Journal state lock failed"` and `"Journal must be unlocked"`) wherever the command only needs the DB handle. Canonical strings are matched by `mapTauriError` on the frontend.
- Security-sensitive command input must be validated in Rust even when the frontend already shapes the UI. Collections representing auth slots, credentials, or policy requirements need duplicate and coverage checks where identity matters.

### Menu Event Pattern — Backend

Emit events in `menu.rs`; the frontend listens in `MainLayout.tsx` or overlay components:

```rust
app.emit("menu-preferences", ())
```

Menu event names are prefixed `menu-`. Since TODO-0065 reduced the native menu to
Preferences + Quit, **`menu-preferences` is the only event emitted** — every other action
lives in the WebView (Header controls, the `⋮` overflow menu, and the JS keyboard
shortcuts in `src/lib/keyboard-shortcuts.ts`). Preferences is also the only remaining
OS-level accelerator (`CmdOrCtrl+,`).

### Import Parser Pattern (Built-in)

To add a new **built-in** import format (compiled Rust):
1. Create `crates/mini-diarium-core/src/import/FORMAT.rs` — parser that reads from `ImportReader` and gives each entry to `AddEntry`. It holds one entry in memory, never the file
2. Add `pub(crate) mod FORMAT;` to `crates/mini-diarium-core/src/import/mod.rs` (import parsers are sealed to the crate as of open-core M2; the only public import path is via the plugin registry)
3. Add a builtin wrapper struct in `crates/mini-diarium-core/src/plugin/builtins.rs` implementing `ImportPlugin`, and register it in `register_all()`

The plugin system (`run_import_plugin`) is the single entry point; no per-format Tauri command is needed. The search reindex hook lives in `src-tauri/src/commands/plugin.rs` (see `// Search index hook:` comment).

For **user-scriptable** formats, users drop a `.rhai` file in `{app_data_dir}/plugins/`. See `crates/mini-diarium-core/src/plugin/rhai_loader/` for the Rhai script contract (`metadata.rs` parses the header, `validate.rs` holds the checks, `install.rs` installs and removes, `runtime.rs` holds the sandboxed engine) and `docs/user-plugins/USER_PLUGIN_GUIDE.md` for the end-user plugin guide and templates.

## Verification Commands

See [journal fixture selection](../docs/best-practices/RUST_BEST_PRACTICES.md#choose-a-journal-fixture-by-behavior) before replacing file-backed or authentication setup in tests.

For the canonical post-task checklist (tests + formatting + CHANGELOG + TODO), see [Post-Task Completion Best Practices](../docs/best-practices/POST_TASK_BEST_PRACTICES.md).

Backend-specific:

```bash
cargo bench -p fenmark-bench                                  # All Rust benchmarks (criterion)
cargo bench -p fenmark-bench -- --exact search/all_match      # One benchmark
```

All backend tests use direct DB connections. No test runs the Tauri command layer except E2E, so keep command cores testable without Tauri.

## Security Rules

The [root rules](../AGENTS.md#security-rules) apply. Backend specifics:

- Auth: A random master key is wrapped per auth slot in `auth_slots` (schema v3). Password slots use Argon2id + AES-256-GCM wrapping; keypair slots use X25519 ECIES. The master key is never stored in plaintext.
- The `DiaryState` holds `Mutex<Option<DatabaseConnection>>` — `None` when locked, `Some` when unlocked
- All commands that access entries must use `with_unlocked_db` (error: `"Journal must be unlocked"`)
- **`unlock_diary_auto` intentionally bypasses `require_all_auth`**: Local-only journals use a device-bound key stored in `config.json` and have no user credential to combine with a second factor. The multi-auth guard only applies to password/keypair journals. Applying it to auto-key journals would always fail and is not the intended policy. See `commands/auth/auth_core.rs` `unlock_diary_auto` doc comment and `docs/decisions/2026-04-passwordless-journal.md` for the full rationale (P20, 2026-05-21 Position A decision).

### Network Isolation Defense-in-Depth Stack (v0.5.0)

The following layers prevent the embedded WebView from making outbound network requests:

1. **`on_navigation` handler** (`lib.rs`) — blocks any URL navigation that is not `tauri://`, `ipc://`, or localhost. This was in place before v0.5.0.
2. **CSP** (`tauri.conf.json`) — explicit `connect-src 'self' ipc: http://ipc.localhost`; `worker-src 'none'`; `child-src 'none'`; `frame-src 'none'`; `object-src 'none'`; `form-action 'none'`; `manifest-src 'none'`.
3. **Init script** (`lib.rs` — `initialization_script_for_all_frames`) — nulls `RTCPeerConnection`, `WebTransport`, `Worker`, `SharedWorker`, `navigator.serviceWorker`, `navigator.sendBeacon`, `navigator.connection`, and `window.open` in all frames before any page script runs. `fetch`/`XMLHttpRequest`/`WebSocket`/`EventSource` stay available because Tauri IPC and the dev server depend on them; external network requests are blocked by CSP and platform WebView handlers. Source of truth: `src/lib/network-isolation-script.ts` — **keep the two copies in sync**.
4. **`on_new_window(Deny)`** (`lib.rs`) — blocks `window.open()` and `target="_blank"` popup creation on all platforms.
5. **Windows `WebResourceRequested`** (`webview_security/windows.rs`) — COM event handler that returns a synthetic `403 Forbidden` response (`SetResponse`) for external HTTP(S) requests (non-localhost).
6. **macOS `WKContentRuleList`** (`webview_security/macos.rs`) — compiled content-blocking rule that blocks all `https?://.*` requests to non-localhost domains at the WebKit engine level.
7. **Linux Flatpak** (`flatpak/io.github.fjrevoredo.mini-diarium.yml`) — no `--share=network` in `finish-args` → kernel namespace blocks all outbound sockets.

**Opener exception**: `tauri_plugin_opener` is retained. User-clicked help/docs links open in the system browser. This is documented in `PHILOSOPHY.md` and `SECURITY.md`. To show a file or folder, call `reveal_in_file_manager` (`commands/platform.rs`), not the plugin: the plugin does not work in the Flatpak sandbox.

## Gotchas and Pitfalls

1. **Current schema is v16** (`SCHEMA_VERSION` in `db/schema/mod.rs`; migrations run through `apply_pending`). What each version changed and why: [docs/SCHEMA_HISTORY.md](../docs/SCHEMA_HISTORY.md). Every bump must also decide the forward-compatibility marker (Gotcha #13). Rules that are active now:
   - **No plaintext index.** The FTS table was removed in v4 because it stored plaintext. `// Search index hook:` comments mark where a future index can attach (see Search below).
   - **Entry lock** (`entries.locked`) prevents accidental edits; it is **not** a security boundary and never goes through the content-save path. Only `set_entry_locked` toggles it. **Core owns the rule**: the entry, tag and attachment writes check it inside their write unit and return `db::ERR_ENTRY_LOCKED` (exactly `"entry is locked"`). Commands pass that error through unwrapped (`mapTauriError` matches it exactly) and add no pre-check. `delete_entry_if_empty` maps it to `Ok(false)`, because its auto-lock and app-close callers cannot show an error. `recalculate_all_word_counts` skips a locked row and counts it in `skipped_locked`. See `crates/mini-diarium-core/API.md` ("Entry lock").
   - **Raw writes are for tests only.** `insert_entry` / `update_entry` skip the lock and the image links, so the façade exports them only with `test-support`. Production code uses the `*_with_images` writes.
   - **Attachments:** links change only through `add_entry_attachment`/`remove_entry_attachment`, per-entry backup restore, and `delete_entry_by_id`; the entry save path never scans HTML for them. `entry_attachments.entry_id` is `ON DELETE RESTRICT` and must not cascade, so an older app cannot drop the links of an attachment-only entry; `delete_entry_by_id` removes the links first. An entry with attachments is never "empty" (`delete_entry_if_empty`, `entry_has_content`). `cleanup_orphaned_attachments` removes orphan blobs. Per-entry restore is atomic per entry.
   - **`preview_enc` can be NULL** for entries not saved since v12; `get_entries_for_timeline` then decrypts the full text.
   - **Connections and keys:** every connection sets `PRAGMA secure_delete = ON`. Password slots upgrade to format v2 on the next password unlock (`auth/upgrade.rs`, after every policy check). Whole-journal restore refuses a snapshot with a lower `db_settings.master_key_generation` or with an original-layout password slot.

2. **Always use `open_connection` / `open_connection_in_memory` — never `Connection::open` directly**: `PRAGMA foreign_keys` is a per-connection setting that SQLite resets on every new connection. Forgetting to set it means `ON DELETE CASCADE` / `ON DELETE RESTRICT` declarations on `entry_tags`, `entry_images`, and any future tables are silently inert. The helpers in `db/schema/create.rs` (`open_connection(path)` for file DBs, `open_connection_in_memory()` for test DBs) apply the pragma automatically. In tests that construct `DatabaseConnection` by hand, call `open_connection_in_memory()` rather than `Connection::open_in_memory()`. **Never bypass this with a direct `Connection::open` call.**

3. **Command registration is two places**: New commands must be added to both `commands/mod.rs` (module declaration) and `generate_handler![]` in `lib.rs`. Missing either causes silent failures or compile errors.

4. **Import behavior (no merge)**: Parsers in `import/*.rs` hand over one entry at a time. Imports always create new entries; there is no date-conflict merging. One import is one transaction (`import::ImportRun::store`): after an error or a cancel nothing is stored. Exports go through `export::run_export` only. Both are jobs: see [the decision record](../docs/decisions/2026-12-imports-exports-any-size.md) before you change the order of cancel, lock and commit. Re-importing the same file creates duplicate entries. The old merge path has been removed from the current codebase.

5. **Auth slots (v3 schema):** Each auth method stores its own wrapped copy of the master key in `auth_slots`. `remove_auth_method` refuses to delete the last slot (minimum one required). `change_password` re-wraps the master key in O(1) — no entry re-encryption needed. `verify_password` exists as a side-effect-free check used before multi-step operations. The `require_all_auth` flag (v6 schema) lives in the `db_settings` table inside `diary.db`, written together with an HKDF-SHA256 MAC derived from the master key. The MAC is written but not yet verified at read time, so it does not protect the policy against someone who can modify the journal file. Change the flag only through `db::set_require_all_auth_policy` (flag and MAC in one write unit). See [`docs/decisions/2026-05-settings-storage-taxonomy.md`](../docs/decisions/2026-05-settings-storage-taxonomy.md) for the full settings storage taxonomy and when to use `db_settings` vs. `config.json`.

6. **Plugin registry is built at startup and replaced on install, remove or reload.** It holds the built-ins and the `.rhai` scripts of `{app_data_dir}/plugins/` (shared across all journals), and is stored as `State<Mutex<PluginRegistry>>`. Lock it only through `commands::plugin::lock_registry`, which recovers a poisoned mutex (TODO-0147), and never run a plugin while you hold the guard. Every change to the folder goes through `PluginStore::change`, which puts changes in sequence and swaps the registry. Log only the plugin ID and `PluginError::code()`, never the message of a script. `src/lib/plugin-errors.ts` translates each `PluginError`: a new variant or a changed message needs a change there (its test compares both files).

7. **Rhai's `export` keyword is reserved**: Export plugin scripts must use `fn format_entries` instead of `fn export`. The `RhaiExportPlugin` wrapper calls `"format_entries"` internally.

8. **Rhai needs its `sync` feature**: it makes `rhai::AST` `Send + Sync`, because plugins run outside the registry lock and on more than one thread. Do not replace it with `unsafe impl`. The Engine is created fresh per invocation.

9. **WebView-level spell checking is a Linux-only concern** (TODO-0081, issue #227): WebView2 and WKWebView route the HTML `spellcheck` attribute to an OS-native text checker, so on Windows/macOS the frontend attribute is the whole feature. WebKitGTK runs no checker until `set_spell_checking_enabled(true)` is called on the `WebKitWebContext`, which defaults to off — so `spellcheck::apply` has a `#[cfg(target_os = "linux")]` body and is a deliberate no-op elsewhere. `webkit2gtk` is a direct dependency only under `[target.'cfg(target_os = "linux")'.dependencies]`; it must stay version-compatible with tauri's so `PlatformWebview::inner()` returns the same `webkit2gtk::WebView` type. Dictionaries are data, not code: the Flatpak manifest installs them to `/app/share/hunspell/`, other Linux packages rely on `/usr/share/hunspell`. `tauri dev` is not a Flatpak dictionary test: it uses host dictionaries, so install the active language's `hunspell-*` package before using it to validate spellcheck. Keep `DEFAULT_REGIONS` in `spellcheck.rs`, the `hunspell-dicts` module in `flatpak/io.github.fjrevoredo.mini-diarium.yml`, and the shipped locale list in `src/i18n/locales/` in sync — a UI language with no matching dictionary silently checks nothing. Chinese (Simplified) and Japanese are documented Flatpak dictionary exceptions; see the manifest and preferences documentation.

10. **The global logger is a capture tap, and `Info`-and-above records reach users** (TODO-0090): `lib.rs` installs `env_logger` via `.build()` + `log_capture::install(...)` instead of `.init()`. Stderr behaviour is unchanged, but every `Info`/`Warn`/`Error` record is also kept in a 200-entry ring buffer and serialized into the debug dump. Three invariants:
    - **Never interpolate user data into `info!`/`warn!`/`error!`.** Journal names, auth-slot labels, tag names, and entry titles must not appear at those levels — no regex can recognise them, so the fix is always at the call site (see the id-only `info!` in `commands/auth/auth_journals.rs`). Paths are the one exception: `log_capture::redact` scrubs the home directory and absolute-path-shaped runs on read.
    - **`Debug`/`Trace` are never captured**, by design — that is where path- and entry-shaped detail is allowed to live.
    - **Nothing inside the ring buffer's mutex may log**, or `CapturingLogger::log` re-enters its own lock and deadlocks.
    The dump's privacy boundary is enforced by `test_build_debug_dump_leaks_nothing_sensitive` in `commands/debug.rs`, which asserts the serialized dump carries no key material, no user-chosen string, and no path shape. A new dump field that fails it is the thing that is wrong.

11. **A snapshot must precede the risky write, and must not block the UI** (TODO-0098). The backup engine lives in core (`backup/`); `commands/backup_triggers.rs` is the app-side wiring that decides *when* it runs. Keep the database and both stores together in `JournalPaths`. See [the safety backup decision](../docs/decisions/2026-12-safety-backup-store.md) for routing and retention.
    - **Failure semantics are deliberately asymmetric.** A failed snapshot is logged and swallowed everywhere except before a schema migration (`db::schema::open`), a master-key rotation (`auth/rotate.rs`) and a whole-journal restore (`backup/restore.rs`), which **abort**. A missing backup is recoverable; a half-rewritten journal is not. Do not "fix" that inconsistency. Every user snapshot goes through `take_user_snapshot`, which also keeps a failure in app data (`backup/failure.rs`), because a folder that cannot be written cannot hold its own failure record. Read the health of user backups with `user_backup_health` (`commands/backup.rs`), not with `backup_health`.
    - **The lock path moves the connection, it does not share it.** `lock_diary_inner` takes the `DatabaseConnection` out of `DiaryState` and hands it to a worker thread, so the backend reads as locked the instant it returns while the snapshot finishes against the moved handle. Any caller that then touches `diary.db` on the filesystem — moving or deleting it — must use `LockCompletion::AwaitFileRelease`, or the open handle makes the operation fail on Windows (`os error 32`). A poisoned state mutex never blocks a lock (TODO-0147): the connection is dropped without a snapshot, the receiver fires at once, and the `db` poison is cleared so the journal can be unlocked again.
    - **The change counter is read from the live file and persisted in the manifest.** `VACUUM INTO` rebuilds the database, so a snapshot's own counter is unrelated to its source's. Reading it back from a snapshot silently breaks deduplication; `test_vacuum_into_resets_the_change_counter` is the permanent guard.
    - **`manifest.json` is plaintext and its contents are a privacy decision.** Timestamps, counts, sizes, versions, and auth-slot *types* only — never entry content, titles, tag names, journal names, auth-slot *labels*, or any filesystem path. `test_manifest_contains_no_user_content` enforces it.
    - **A selected backup folder can hang, disappear or be shared** (TODO-0174, [ADR](../docs/decisions/2026-12-user-backup-folder.md)). `JournalPaths.external` holds it. Do no I/O on that folder while you hold `backup_ops`, `inspection`, `db` or `paths`: triggers write to the local outbox, and `commands/external_backups.rs` copies later through `FolderOp`, which has a no-progress limit. A cancelled operation must not commit, so check it again under the commit lock. SQLite opens only a staged local copy. The folder path stays out of logs, manifests, `JournalInfo` and every response before unlock.

    Snapshot verification checks that the live master key **decrypts content in** the snapshot. It cannot "unwrap an auth slot": a `wrapped_key` is unwrapped *by a credential* to produce the master key, so holding the master key does not reverse it.

12. **Inspecting a snapshot opens a second decrypted database with a second master key** (TODO-0098 Milestone 4). `commands/backup_inspect.rs` is the IPC surface; the engine is `mini_diarium_core::backup::inspect`. Three constraints:
    - **The handle lives in `DiaryState.inspection`, not in its own managed state.** That is what makes `lock_diary_inner_with` tear it down — every lock path (idle timer, OS session lock, focus loss, journal switch, app exit) funnels through that one function, so the invariant holds by call graph rather than by a caller remembering a second teardown. The teardown runs **before** the already-locked early return, which is what covers the journal-switch case.
    - **The connection is read-only at the SQLite level, and no migration runs.** Opening a snapshot as a journal writes to it — `update_slot_last_used` alone destroys the restore point ([KI-11](../docs/KNOWN_ISSUES.md)) — and migrating one would rewrite the copy taken *because* a migration was the risk. `list_snapshot_entries` adapts to whatever schema the snapshot carries instead.
    - **A snapshot may need a different credential than the live journal.** After a password change the snapshot keeps the old wrapped key (finding B-11), so `check_backup_credentials` compares the plaintext auth-slot rows and says so *before* the user is prompted. It needs no key and works while the journal is locked.

13. **Every open path calls the forward-compatibility guard first, and every schema bump must decide `min_reader_version`** (TODO-0122, [ADR](../docs/decisions/2026-09-schema-forward-compatibility.md)). `db/schema/compat.rs` refuses a journal (`ensure_journal_readable`) or snapshot (`ensure_backup_readable`) whose `schema_version > SCHEMA_VERSION`, unless `db_settings.min_reader_version` parses to `<= SCHEMA_VERSION`. Three constraints:
    - **A new open path must call the guard directly after opening the SQLite file**, before any write (`update_slot_last_used`) and before the KDF — a refused file must stay byte-for-byte unchanged. `migrate_with_pre_migration_snapshot` repeats the check as a backstop, but it runs after the slot write.
    - **A schema bump must decide the marker, in two places.** Only a migration an older app can ignore *while writing* (no new invariant, FK, or column it must maintain) may keep older readers in by writing `min_reader_version`; anything else must `DELETE` the row. When in doubt, delete it. Write the state explicitly in the migration step (inside its transaction) **and** in `create_schema` — fresh journals never run migrations. v14 attachments would not have qualified (TODO-0123).
    - **The tripwire test fails on every bump until the decision is recorded.** Update `MARKER_DECIDED_FOR_SCHEMA_VERSION` and `EXPECTED_MARKER` in `compat.rs` tests; `test_fresh_and_migrated_journals_agree_on_the_marker` checks that `create_schema` and the migrations agree. The full checklist is the module doc of `compat.rs`.

14. **Several journals can share one folder.** Each `JournalConfig` in `{app_data_dir}/config.json` is a `path` (folder) plus a `db_filename` (`diary.db` when absent), and only an identical pair is refused as a duplicate. Never identify a journal by its folder alone. `DiaryState` holds one connection: a journal switch locks first, then publishes one `JournalPaths` value for the database and both backup stores.

## Common Task Checklists

### Adding a New Tauri Command

1. Write the function in the appropriate `src-tauri/src/commands/*.rs` file (or create a new module and add it to `commands/mod.rs`)
2. Register in `lib.rs` `generate_handler![]` macro
3. Add typed wrapper in the matching command-category sub-file under `src/lib/tauri/`

**If the command is not yet ready to ship**, gate it behind the `experimental` feature instead of blocking the PR:

```rust
// In commands/your_module.rs — gate consumer-only imports too, or clippy -D warnings fails
#[cfg(feature = "experimental")]
use crate::commands::auth::DiaryState;
#[cfg(feature = "experimental")]
use tauri::State;

#[cfg(feature = "experimental")]
#[tauri::command]
pub fn your_command(_state: State<DiaryState>) -> Result<(), String> {
    todo!()
}
```

```rust
// In lib.rs generate_handler![] — Tauri's macro parses outer attributes before each path,
// so #[cfg] here compiles out both the match arm and all references inside it.
#[cfg(feature = "experimental")]
commands::your_module::your_command,
```

Activate during development: `cargo build --features experimental`. See `docs/decisions/2026-06-feature-flags.md` for the full strategy.

### Adding a New Import/Export Format

**Option A: Built-in (compiled Rust)**

Import: follow the three steps in "Import Parser Pattern (Built-in)" above. Export: add the writer in `crates/mini-diarium-core/src/export/`, implement `ExportPlugin` in `plugin/builtins.rs`, and register it in `register_all()`. The JSON export is an array under `"entries"`, and each entry has its `id`; it is not an object with dates as keys ([format](../website/docs-src/05-export.md)).

The plugin runner (`run_import_plugin` / `run_export_plugin`) dispatches to the builtin. No per-format Tauri command is required — the frontend discovers available formats via `list_import_plugins()` / `list_export_plugins()`.

**Option B: User-scriptable (Rhai)**

Users drop a `.rhai` file in `{app_data_dir}/plugins/`. The file must have a `// @name` and `// @type` comment header; the other keys are optional. Import scripts define `fn parse()`, and export scripts define `fn format_entries()`. The older forms with one parameter still work, with a limit of 100 MB. See `docs/user-plugins/USER_PLUGIN_GUIDE.md` for templates and `crates/mini-diarium-core/src/plugin/rhai_loader/` for the runtime (`runtime.rs` holds the engine, `import_script.rs` and `export_script.rs` the functions of each type).

### Search

Full-text search was originally provided by a SQLite FTS5 table, removed in schema v4
(v0.2.0) because it stored diary content in plaintext, defeating the AES-256-GCM
encryption. Search was reintroduced as an in-memory scan over decrypted entries: each
query decrypts the journal entries (reusing `queries::get_all_entries`, the same decrypt
path used by export/stats), matches case- and accent-folded terms with AND semantics,
builds HTML-escaped `<mark>` snippets, and discards everything — nothing searchable is
ever written to disk.

**Interface contract:** keep `SearchResult`, `search_entries` (Rust), `searchEntries` (TS),
`SearchBar.tsx`, `SearchResults.tsx` and `src/state/search.ts`. A future index must fit behind
them.

The scan is in `crates/mini-diarium-core/src/search/`; `text.rs` has no DB or crypto code. `SearchBar.tsx` uses a monotonic latest-wins guard, so keep it when you change the debounce.

**Trigger:** Header search button + Cmd/Ctrl+F (`MainLayout` keydown handler). A result
click sets the entry deep-link before the date so the editor opens the exact entry (a day
can hold multiple entries), then switches `mainView` to `editor` and closes the overlay.

**Indexing hook points** (`// Search index hook:` comments) remain in
`db/queries/entries/{insert,update,delete}.rs` and `src-tauri/src/commands/plugin.rs`. They are unused
today because the in-memory scan needs no persistent index, but mark where a future index
would plug in.

**Performance:** the scan is O(n) over all entries per query, debounced 500 ms on the
client and capped at 200 results displayed to the UI; the backend returns `total_matches` 
(pre-truncation count) so the UI can report "Showing first 200 of 1200" when results exceed the cap.
This is acceptable for the personal-journal scale this app targets. If a future index is added, it must satisfy the original constraint:

1. **No plaintext on disk** — the index must be encrypted or derived in a way that does
   not expose entry content to raw file access (e.g. encrypted FTS / SQLCipher, an
   encrypted trigram index, or an in-memory index rebuilt at unlock time).
2. **Schema migration** — bump `SCHEMA_VERSION` in `db/schema/mod.rs` and add a migration
   step in `db/schema/migrations/`.
