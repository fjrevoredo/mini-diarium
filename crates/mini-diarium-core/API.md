# `mini-diarium-core` — Public API

This document is the **curated public surface** of `mini-diarium-core`: the deliberate API
that consumers (the desktop app crate `mini-diarium`, a future `minidiarium-plus`, and
eventually a WASM tier) call. It was defined in open-core **M2 (TODO-0077)**.

**Rule of thumb:** if a name is not listed here, it is an implementation detail. It may be
`pub` inside the crate for internal reuse, but it is sealed behind a `pub(crate)` module or
otherwise not re-exported at a module root, so external crates cannot name it. Treat anything
unlisted as subject to change without notice.

Each item below is reachable at the path shown (e.g. `mini_diarium_core::db::insert_entry_with_images`).

---

## Contract & compatibility

### Status: pre-1.0, internal

The crate is version `0.1.0` and is consumed **only** as a path dependency by
`mini-diarium` in this repository. **Any item listed here may change without notice**:
no deprecation window, no semver promise, no changelog obligation beyond this
repository's own `CHANGELOG.md`.

Open-core **M4a** settled distribution on 2026-07-24 and this status is the deliberate
consequence, not a placeholder: the crate is distributed as a **tagged git dependency**,
is **not** published to crates.io, and stays on an independent `0.x` version decoupled
from the app's. A consumer pins a git tag, so façade churn is its scheduling decision —
which is what makes deferring a semver promise affordable. See
[`docs/decisions/2026-07-core-crate-distribution.md`](../../docs/decisions/2026-07-core-crate-distribution.md)
for the rationale, the publishing prerequisites, and the conditions that would reopen it.

What this document *does* guarantee today is narrower and still useful: it is the complete
list of names an external consumer is allowed to reach for, and it is kept truthful
(see [Change rule](#change-rule)). It is **not** an external stability promise, and the
crate should not be presented as a dependency-ready stable API until that ADR is reopened
and says so.

The boundary is enforced by **module visibility + code review**. An automated
`cargo-public-api` guard (fail CI when the public surface changes without a corresponding
API.md update) is an explicit **deferred follow-up** — see OPEN_CORE_STRATEGY.md §10.

### MSRV / edition

Rust **1.95** (pinned in `rust-toolchain.toml`), edition **2021**. Bumping the toolchain is
a contract change and updates this line.

### Error policy

Every fallible function returns `Result<_, String>`. **The error text is a display value,
not a branch key** — consumers must not pattern-match on it, and its wording may change in
any commit.

There is exactly one honest exception, and it exists because the desktop app predates this
contract: `mapTauriError` (`src/lib/errors.ts`) classifies backend errors by **regex
heuristics** to pick a localized message. Core owns five of the phrases it keys on:

| Phrase | Produced by | Consumer behaviour |
|---|---|---|
| `"Incorrect password"` | `auth/password.rs`, `db/schema/open.rs` | mapped to the localized "incorrect password" message |
| any `rusqlite` / `sqlite` / `argon2` substring | propagated driver/KDF errors | collapsed into a generic "internal error" |
| `"This journal requires a newer version of the app…"` | `db/schema/compat.rs` (`JOURNAL_TOO_NEW`) via every `open_*`, `peek_auth_slot_types` | mapped to the localized "update the app" message |
| `"This backup requires a newer version of the app…"` | `db/schema/compat.rs` (`BACKUP_TOO_NEW`) via `backup::inspect`, `backup::restore` | mapped to the localized "update the app" message |
| `"entry is locked"` | `db::ERR_ENTRY_LOCKED`, returned by the lock-enforcing entry writes | matched **exactly** (`/^entry is locked$/i`), so it must reach the frontend unwrapped |
| `"The encryption key of this journal was replaced in another window…"` | `db::ERR_KEY_REPLACED_ELSEWHERE`, returned by any write unit on a handle whose master-key generation is older than the stored one | matched by its start, mapped to the localized "lock and unlock again" message |

Renaming any of them is a contract change and requires updating `src/lib/errors.ts` in the same
commit. Every other error string is free-form.

### Secrets

No public API returns a master key or a raw `rusqlite::Connection`.
`DatabaseConnection::{conn, key}` are `pub(crate)` by design; operations that need the
master key are exposed as composed functions instead (e.g. `auth::add_password_slot`).
Passwords and key material are never logged, printed, or serialized.

### Handle & mutation semantics

Blanket rules, so individual entries below do not repeat them:

- **Unlocked handle required.** Every `db::*` function that takes `&DatabaseConnection`
  operates on an already-unlocked journal; obtaining one is the job of the
  `create_database*` / `open_database*` constructors. The single exception is
  `db::peek_auth_slot_types`, which takes a **path** and needs neither a handle nor a key.
- **Session identity.** `DatabaseConnection::session_id() -> u64` is unique within the process
  and never reused: every open (create, unlock, re-unlock of the same file, the reopen after a
  restore) gets a new id. A caller that drops its lock on the handle and takes it again must
  compare session ids, not paths, before it uses ids it read earlier: lock and re-unlock,
  A → B → A, and a file replaced at the same path all keep the path. Compare and use the handle
  under one lock (the app's `with_same_session`).
- **Transactions.** Every composed write runs as one atomic write unit through the
  crate-private `with_write_transaction` (`db/queries/transaction.rs`):
  `insert_entry_with_images`, `import::ImportRun::store` (the whole import is one unit), `update_entry_with_images`, `save_editor_entry` (returns `SaveOutcome::Saved` or `ProtectedClear`), `delete_blank_entry`, `delete_entry_by_id`,
  `recalculate_all_word_counts`, `add_tag_to_entry`, `remove_tag_from_entry`,
  `add_attachment_to_entry`, `remove_attachment_from_entry`, and each entry of
  `backup::restore_entries_from_snapshot`. Called alone, a unit opens `BEGIN IMMEDIATE` and
  ends with `COMMIT`, or attempts `ROLLBACK` on an error or a panic. If that `ROLLBACK` itself
  fails and leaves the transaction open, later helper writes are refused (see below) until the
  connection is dropped, which rolls the transaction back. Called inside another unit, it nests
  as a `SAVEPOINT`: an inner failure undoes only the inner work, and the outermost unit owns the
  final commit. The connection counts the units it has open, so the helper nests only inside a
  unit **it** opened. It refuses, before any SQL runs, a transaction that something else opened
  (`"write refused: an unexpected transaction is open"`), and a call made after SQLite itself
  rolled back the whole transaction (for example `SQLITE_FULL`) under an open unit
  (`"write refused: the enclosing write unit was rolled back"`). That second case, and a nested
  rollback that fails, poison the outermost unit: it never commits. If its closure returns an
  error, that error is returned unchanged; if its closure returns `Ok`, the unit rolls back and
  returns the "enclosing write unit was rolled back" error. Callers must still propagate an
  inner error: raw SQL that runs after a swallowed error writes in autocommit mode. The
  lower-level `insert_entry` / `update_entry` are single-statement writes
  with no transaction of their own — they are the crate-internal primitives the
  `*_with_images` variants compose. The façade exports them **only** with the `test-support`
  feature (test fixtures and benches); the default build does not have them.
- **Entry lock.** A locked entry is read-only. These writes check the lock inside their write
  unit and return `Err(ERR_ENTRY_LOCKED)` (exactly `"entry is locked"`) without a change:
  `update_entry_with_images`, `delete_entry_by_id`, `add_tag_to_entry`,
  `remove_tag_from_entry`, `add_attachment_to_entry`, `remove_attachment_from_entry`.
  `set_entry_locked` is the toggle and is not checked. `recalculate_all_word_counts` skips
  locked rows. `insert_entry_with_images` and per-entry restore create new rows, which are never locked.
  The `test-support`-only primitive `update_entry` does **not** check the lock: it is the
  primitive `insert_entry_with_images` uses on its new row, and the default build does not
  export it. Call `update_entry_with_images` to edit an existing entry.
  Journal-wide tag operations (`delete_tag`, `rename_tag`) also reach locked entries: deleting
  a tag removes it from every entry through `ON DELETE CASCADE`.
  Input validation comes before the lock check, so invalid input on a locked entry returns the
  validation error (for example an empty attachment), not `ERR_ENTRY_LOCKED`. A caller that
  reads the input from a file (the app's `add_entry_attachment`) reads and validates it before
  the call, never inside the write unit: `BEGIN IMMEDIATE` holds SQLite's write reservation.
- **Foreign keys.** Connections are always opened through `db::schema`'s `open_connection`,
  which sets the per-connection `PRAGMA foreign_keys = ON` that all `ON DELETE CASCADE` /
  `RESTRICT` declarations depend on.
- **Encryption.** Entry title/text/preview/metadata, tag names, daily headings, and image bytes are
  AES-256-GCM encrypted at the application layer before they reach SQLite, via the
  `format` field codec (see [`format`](#format--at-rest-encrypted-row-field-codec)) —
  which lives in the `rusqlite`-free `mini-diarium-crypto` crate, not core. `db::queries`
  only assembles rows and binds the resulting bytes as SQL params. The SQLite container
  itself is *not* encrypted — that is why an unauthenticated peek is possible.

### Serde guarantees

Field names of the IPC-visible types **are frozen**: the frontend's TypeScript interfaces
(`src/lib/tauri/*.ts`) mirror them verbatim, so renaming one silently breaks the UI.

| Type | Serialized fields |
|---|---|
| `DiaryEntry` | `id`, `date`, `title`, `text`, `word_count`, `date_created`, `date_updated`, `metadata` (omitted when `None`), `locked` |
| `EntryMetadata` | `fontFamily`, `fontSize` (**renamed** from `font_family`/`font_size`; each omitted when `None`) |
| `TimelineRow` | `id`, `date`, `title`, `preview`, `locked`, `tag_ids` |
| `Tag` | `id`, `name`, `created_at` |
| `ImageData` | `id`, `mime_type`, `data_base64` |
| `ImageSummary` | `id`, `mime_type`, `created_at`, `thumbnail_mime_type`, `thumbnail_data_base64`, `width`, `height`, `byte_size`, `usage_count`, `first_entry_date`, `latest_entry_date` |
| `ImageSummaryPage` | `items`, `has_more` |
| `ImageSummarySort` | enum, `snake_case`: `newest`, `oldest`, `most_used` |
| `AttachmentSummary` | `id`, `name` (decrypted per-entry file name), `mime_type`, `byte_size`, `created_at` — metadata only, never the bytes |
| `AuthMethodInfo` | `id`, `slot_type`, `label`, `public_key_hex` (`null` for password slots), `created_at`, `last_used` |
| `ContentCounts` | `tags`, `entry_tag_links`, `images`, `entry_image_links`, `images_missing_thumbnail`, `custom_font_families`, `custom_font_rows`, `locked_entries`, `entries_with_metadata`, `entries_missing_preview`, `attachments`, `entry_attachment_links` — all `i64`. Serialized into the debug dump file, so this is also a **support-artifact** contract |
| `KeypairFiles` | `public_key_hex`, `private_key_hex` |
| `JournalPeek` | `slots`, `require_all_auth` |
| `AuthSlotPeek` | `id`, `slot_type`, `label` |
| `PluginInfo` | `id`, `name`, `file_extensions`, `builtin`, `version`, `author`, `description`, `homepage`, `min_app_version` (last five omitted when `None`) |
| `PluginDetails` | the fields of `PluginInfo`, plus `type` (`import` or `export`) |
| `PluginFailure` | `id`, `file_name`, `reason` (a `PluginError`) |
| `PluginError` | `code` (stable `snake_case` name), `detail` (string, only for some codes; can hold text of the script, so never log it) |
| `ScriptPreview` | `plugin` (`PluginDetails`), `source`, `fingerprint`, `replaces` (`null` or `file_name` + `plugin`) |
| `SearchResult` | `id`, `date`, `title`, `snippet` |
| `SearchResponse` | **`camelCase`**: `results`, `totalMatches` |
| `JournalConfig` | `id`, `name`, `path`, `auto_key`, `db_filename`, `require_all_auth` (last three omitted when `None`) — this is the on-disk `config.json` shape, so it is also a **file-format** contract |
| `JournalInfo` | `id`, `name`, `path`, `auto_protected`, `require_all_auth`, `db_filename` — the IPC-safe DTO; never carries the raw `auto_key` |
| `PrintLabels` | **deserialize-only** input: `generated_label`, `tags_label`, `no_entries_label`, `months`, `attachments_label` (`#[serde(default)]` → `"Attachments:"`) |
| `ImportResult` | `entries_imported`, `entries_skipped`, `pictures_skipped` (list of `SkippedPicture`) |
| `SkippedPicture` | `entry`, `date`, `picture` |
| `JobProgress` | `bytes_read`, `bytes_total`, `entries_done`, `entries_total` |

### Change rule

Any change to a listed symbol's **name, signature, serde field, or error class** updates
this file **in the same commit**. Adding a new public name means adding it here; if it is
not worth listing, it should not be `pub`.

---

## `db` — encrypted database layer

Everything is reached at the `db` root. The `db::queries` and `db::schema` sub-modules are
sealed (`pub(crate)`); the names below are re-exported at `db`.

### Handle & constants
- `DatabaseConnection` — the open, unlocked journal handle. **`conn()` and `key()` are
  intentionally NOT public** (they are `pub(crate)`): no raw `rusqlite::Connection` and no
  master key ever escape the crate. Bespoke SQL and master-key wrapping are exposed as
  dedicated functions instead.
- `SCHEMA_VERSION: i32`
- `MAX_STORED_BLOB_BYTES: usize` — 20 MB cap shared by images and attachments
- `DEFAULT_ATTACHMENT_MIME` — `application/octet-stream`
- `ERR_ENTRY_LOCKED: &str` — `"entry is locked"`, the error a lock-enforcing write returns
  for a locked entry (see [Error policy](#error-policy))
- `ERR_KEY_REPLACED_ELSEWHERE: &str` — the error every write unit returns when the journal's
  master key was replaced through another handle after this handle opened it (see
  [Error policy](#error-policy))
- `from_parts(conn, key)` — test-only constructor, gated behind `#[cfg(any(test, feature = "test-support"))]`.
- `with_key(self, key)` — test-only, behind the same gate: the same connection with another key.

### Types
`DiaryEntry`, `EntryMetadata`, `TimelineRow`, `Tag`, `ImageData`, `ImageSummary`,
`ImageSummaryPage`, `ImageSummarySort`, `WordCountRecalculationResult`, `AttachmentSummary`.

### Open / create (unlock)
- `create_database`, `create_database_auto`
- `test_password_journal(path)` (tests and `test-support` only) creates a fresh password journal at the minimum accepted cost for backup fixtures. Use `fixture_password()` to reopen these journals in the same test process.
- `test_journal()` (tests and `test-support` only) creates a fresh in-memory encrypted local-key journal for tests that never reopen it or inspect password slots.
- `open_database`, `open_database_auto`, `open_database_with_keypair`

### Entry CRUD

Entry edits and deletions check only the image links they remove. The last reference releases the encrypted image in the same transaction. Unrelated orphan rows are left untouched.

- `insert_entry_with_images` → **`Result<i64, String>`** (returns the new AUTOINCREMENT row
  id), `update_entry_with_images`
- `get_entry_by_id`, `get_entries_by_date`, `get_all_entries`
- `get_filtered_entries(db, &EntryFilter)` — `EntryFilter { date_from, date_to, dates, tag_ids }`. An entry
  must meet each condition that is set, and has one or more of `tag_ids`. An empty list selects nothing.
  `check_count` gives `ERR_NO_ENTRIES_MATCH` when a filter selected nothing.
- `get_all_entry_dates`, `get_locked_entry_dates`, `get_entries_for_timeline`
- `delete_entry_by_id`, `is_entry_locked`, `set_entry_locked`, `count_words`
- `recalculate_all_word_counts(db) -> Result<WordCountRecalculationResult, String>` — bulk
  on-demand rescan; skips locked entries and never touches `date_updated`
- **`test-support` only** (test fixtures and benches; not in the default build):
  `insert_entry` → `Result<i64, String>`, `update_entry` — raw row writes with no lock check
  and no image links (see [Entry lock](#handle--mutation-semantics))

### Entry-empty rule
- `entry_is_empty(db, id) -> Result<Option<bool>, String>` — whether the **stored** entry is
  empty: blank title, blank body, and no attachments. `None` when the entry does not exist.
- `is_blank_entry_text(title, text) -> bool` — the text-only half of the same rule, for
  checking incoming arguments before a row is read. The body counts as blank only when it holds
  nothing but an allowlist of empty editor wrappers (`<p></p>`, `<p><br></p>`, `&nbsp;`, …); any
  unknown or malformed markup counts as content. The title is plain text, not HTML.
- Blank-entry cleanup and hard delete stay separate: `delete_entry_by_id` does not consult this
  rule.

### Tags
- `create_tag`, `get_all_tags`, `rename_tag`, `delete_tag`
- `add_tag_to_entry`, `remove_tag_from_entry`, `get_tags_for_entry`
- `get_entry_dates_by_tag`, `get_tags_names_map`

### Daily headings
One ordered list of plain-text headings per journal, stored as one encrypted `entry_templates`
row. JSON and Markdown exports do not contain it.
- `get_daily_headings(db) -> Result<Vec<String>, String>` — the list in its order; empty when
  the journal has none. A list that cannot be read (damaged, or a body version of a newer app)
  is an error, never an empty list.
- `set_daily_headings(db, &[String]) -> Result<Vec<String>, String>` — replaces the list and
  returns it as stored (each heading trimmed). An empty list deletes the row. Refuses a blank
  heading, a control character or line break, and input over the limits; also refuses when the
  stored list cannot be read. A refused call writes nothing, and no error contains heading text.
- `MAX_DAILY_HEADINGS` (20), `MAX_DAILY_HEADING_CHARS` (200, characters, not bytes)

### Images
- `get_images_for_entry`, `list_image_summaries_filtered`, `get_image_by_id`,
  `resolve_image_refs_in_entries`
- `strip_image_id_refs(html) -> String` — removes every `<img src="image-id://N">` tag; other
  `<img>` tags (e.g. `data:` URIs) and plain-text mentions stay. For text from outside this
  journal (import): its stored image ids belong to another journal and could otherwise link an
  unrelated image here — the image counterpart of `strip_attachment_refs`.
- (`upsert_image`, link/extract/cleanup helpers, and the `<img>` src rewriter
  `rewrite_image_id_srcs` remain `pub(crate)`.)

### Attachments (TODO-0114)
Content-addressed encrypted file store (`attachments`) plus a per-entry link table
(`entry_attachments`) that carries the encrypted file name. Only these functions touch the
links — the entry save path never does.
- `add_attachment_to_entry(db, entry_id, name, bytes) -> Result<AttachmentSummary, String>` —
  one write unit that stores the blob and links it. Rejects empty and over-`MAX_STORED_BLOB_BYTES`
  content and invalid names (blank, > 255 chars, `/`, `\`, or any control character). The same
  bytes added twice to one entry return the existing link; the first name is kept. The MIME type
  comes from the name's extension.
- `list_entry_attachments(db, entry_id)` (oldest link first), `get_attachments_map(db) ->
  HashMap<i64, Vec<AttachmentSummary>>` (for exports), `entry_has_attachments(db, entry_id)`
- `remove_attachment_from_entry(db, entry_id, attachment_id) -> Result<bool, String>` — unlinks and
  deletes orphan blobs in one transaction; `false` when the link did not exist.
- `read_attachment_bytes(db, entry_id, attachment_id) -> Result<Option<Zeroizing<Vec<u8>>>, String>`
  — scoped to the entry's own links.
- `strip_attachment_refs(html) -> String` — removes every `data-attachment-ref` span. For text
  from outside this journal (import): its ref ids belong to another journal and could otherwise
  resolve to an unrelated attachment here.
- (The blob-store, link, orphan-cleanup, and extension→MIME helpers remain `pub(crate)`. They do
  not check the entry lock and are not atomic alone; `add_attachment_to_entry`,
  `remove_attachment_from_entry`, `delete_entry_by_id`, and per-entry restore compose them inside
  one write unit.)

### Auth-slot management
- `get_password_slot`, `get_keypair_slot_by_pubkey`, `list_auth_slots`, `insert_auth_slot`,
  `delete_auth_slot`, `count_auth_slots`, `update_auth_slot_wrapped_key`,
  `update_slot_last_used` (takes `&DatabaseConnection`), `get_auth_slot_type`

### `db_settings` (operate on `&DatabaseConnection`)
- `get_db_setting`, `set_db_setting`, `delete_db_setting`
- `verify_require_all_auth`, `write_require_all_auth_mac`, `set_require_all_auth_policy` (flag + MAC, or removal of both, in one write unit)
- (The raw-`&rusqlite::Connection` forms `*_conn` stay `pub(crate)` — used only by in-crate
  tests exercising the missing-table paths.)

### Locked-journal peek (no handle, no key)
- `peek_auth_slot_types(path) -> Result<JournalPeek, String>` — reads auth-slot types/labels
  and the `require_all_auth` flag straight from a **locked** journal file, so an unlock screen
  knows which credentials to ask for. Excludes `auto` slots; never returns `wrapped_key` or
  `public_key`. A missing file yields an empty peek **without creating it**; a pre-v6 journal
  with no `db_settings` table yields `require_all_auth: false`.
  The flag is read here **without** its HKDF MAC (there is no key to verify with). That is not
  a bypass: this value only decides what the UI *asks* for — enforcement stays with the
  MAC-verified, fail-safe `verify_require_all_auth` on the unlocked path.
- Types: `JournalPeek`, `AuthSlotPeek`

### Introspection / stats
- `read_schema_version`, `read_engine_versions`, `get_entry_date_word_counts`
- `read_content_counts(db) -> Result<ContentCounts, String>` — per-feature row counts for
  the debug dump. Plain `SELECT COUNT(*)` only: **nothing is decrypted**, so no entry text,
  tag name, or image byte is materialised. Deliberately not built on `get_all_tags` /
  `list_image_summaries_filtered`, which do decrypt.
- Type: `ContentCounts`

### Custom fonts
- `list_custom_font_rows`, `custom_font_has_weight`, `upsert_custom_font`,
  `delete_custom_font_family`, `get_custom_font_weight_data`

---

## `auth` — authentication methods & master-key wrapping

The pure cryptographic parts of this surface — `SecretBytes`, `KeypairFiles`, the four method
types, `generate_keypair`, and `derive_public_key` — are **re-exported from
[`mini-diarium-crypto`](../mini-diarium-crypto/API.md)** (open-core M3a / TODO-0082); they live
in that `rusqlite`-free crate. The db-coupled parts (`AuthMethodInfo`, `add_password_slot`,
`add_keypair_slot`) stay in this crate. Consumers reach the whole surface at
`mini_diarium_core::auth::…` regardless. The `auth::{auto_key, keypair, password}` sub-modules
are sealed (`pub(crate)`).

### Types
`SecretBytes`, `AuthMethodInfo`, `KeypairFiles`, `PasswordMethod`, `KeypairMethod`,
`PrivateKeyMethod`, `AutoKeyMethod`.

### Functions & methods
- `generate_keypair`, `derive_public_key`
- `PasswordMethod::{wrap_master_key, unwrap_master_key}`,
  `KeypairMethod::wrap_master_key`, `PrivateKeyMethod::unwrap_master_key`
- **Composed slot ops** (encapsulate the master-key wrap that `conn()`/`key()` sealing removes
  from consumers):
  - `add_password_slot(db, label, password) -> Result<i64, String>`
  - `add_keypair_slot(db, label, public_key: [u8; 32]) -> Result<i64, String>`
- **Password replacement with a key file** (TODO-0165):
  - `replace_password_with_key_file(db, legacy_config_requires_all: bool, private_key:
    Zeroizing<[u8; 32]>, new_password: &str) -> Result<(), String>` — re-wraps the session
    master key under `new_password` in the existing password slot (one `UPDATE`; id, label,
    `created_at` and `last_used` stay). It runs only when the key file unwraps a registered
    keypair slot to exactly the session master key (constant-time compare), and only when the
    policy allows it.
  - `key_file_replacement_policy_allows(db, legacy_config_requires_all) -> Result<bool, String>`
    — `true` only when `require_all_auth` is absent or `"false"`, no MAC row exists, and the
    legacy flag is `false`. A `db_settings` read error is an `Err`, never `true`.
  - `can_replace_password_with_key_file(db, legacy_config_requires_all) -> Result<bool, String>`
    — the policy allows it and the journal has both a password slot and a keypair slot.
  - Error constants: `ERR_KEY_FILE_REPLACEMENT_POLICY`, `ERR_KEY_FILE_NOT_ACCEPTED`.
  - The caller reads the legacy flag with `config::load_legacy_require_all_auth_for_db_path`
    for the open session's database path, under the same guard as the call, and refuses on
    its `Err`.

- **Password-slot format upgrade**:
  - `upgrade_password_slot_format(db, password) -> Result<bool, String>` — re-wraps every
    password slot that `password` opens to the session master key and that is not in the
    current format (v2). Each write is a compare-and-swap on the slot's old bytes in one
    transaction, which also deletes the legacy `metadata` password rows. `Ok(false)` when
    nothing changed. The app calls it after a successful password unlock, after every
    policy check; a failure there is logged and does not fail the unlock.
  - `password_slot_formats(db) -> Result<Vec<bool>, String>` — current-format flag per
    password slot; reads headers only.
  - `rewrite_password_slots_original_layout_for_tests` — `test-support` only.
- **Master-key rotation**:
  - `rotate_master_key(&mut DatabaseConnection, RotationMaterial) -> Result<RotationReport, String>`
    — after fresh proof (`RotationMaterial { password, private_key, auto_key }`, all
    `Zeroizing`), generates a new random master key and, in one write transaction,
    re-encrypts every encrypted column, recomputes the keyed fingerprints and the
    `db_settings` MAC, re-wraps every auth slot (compare-and-swap), increments
    `db_settings.master_key_generation`, and deletes the legacy `metadata` password rows.
    The handle switches to the new key only after commit; on any error nothing changes.
    The proof rule: a journal with a password slot needs the password; otherwise a
    registered key file; an auto-only journal needs its device key.
  - `RotationReport { generation: u64, slots: usize }` (serde: field names as written).
  - Error constants: `ERR_ROTATION_PROOF`, `ERR_ROTATION_PASSWORD_REQUIRED`,
    `ERR_ROTATION_AUTO_KEY_REQUIRED`.

There is intentionally **no `rewrap` function**: `change_password` recovers the master key by
unwrapping the current password slot, so it needs no separate helper.

---

## `crypto` — the reusable cryptographic kernel

**Re-exported from [`mini-diarium-crypto`](../mini-diarium-crypto/API.md)** (open-core M3a /
TODO-0082) — the `rusqlite`-free crate where the cipher and password hashing actually live.
Reached at `crypto::cipher` / `crypto::password` (also used by benches).

- `cipher::{Key, encrypt, decrypt, CipherError, tag_name_fingerprint, image_fingerprint}`
- `password::{hash_password, verify_password, derive_key_from_phc_hash, generate_salt, PasswordError}`

---

## `format` — at-rest encrypted-row field codec

**Re-exported from [`mini-diarium-crypto`](../mini-diarium-crypto/API.md)** (open-core M3b /
TODO-0083) — the `rusqlite`-free crate where the encrypted-row field codec now lives. Reached at
`format::…`. This is the only plaintext↔ciphertext transform used by every encrypted entry/tag/
image row; `db::queries` re-exports it internally under the historical names.

- `format::{encrypt_for_storage, decrypt_utf8, decrypt_bytes}`

---

## `search` — in-memory full-text search

- `SearchResult`, `SearchResponse`, `MAX_RESULTS`
- `search_entries_cancellable(db, query, cancelled)` checks the predicate before decryption of each row and discards partial results on cancellation.
- `search_entries(db, query) -> Result<SearchResponse, String>`

The scan decrypts one row at a time in descending date and ascending ID order. It retains at most 200 results, counts every match and validates encrypted metadata even after reaching the limit. It never persists a plaintext index.

---

## `config` — journal configuration (`config.json`)

- Types: `JournalConfig`, `JournalInfo`
- `generate_journal_id`, `load_diary_dir`, `save_diary_dir`, `load_journals`, `save_journals`,
  `load_active_journal_id`, `save_active_journal_id`, `save_journal_auto_key`,
  `set_journal_require_all_auth`
- `load_legacy_require_all_auth_for_db_path(app_data_dir, db_path) -> Result<bool, String>` —
  strict read of the deprecated per-journal `require_all_auth` flag of the journal whose
  database path (`journal_db_paths`) is `db_path`. It returns `Err` when the file is unreadable
  or unparseable, or when not exactly one journal has that path, so a policy caller can fail
  closed.

### Location and filename helpers

Both are pure — no I/O, no platform lookup beyond `cfg!(windows)` — so the caller owns creating
the directory and deciding what to do when it cannot.

- `default_journal_dir(app_data_dir, documents_dir: Option<&Path>, is_dir: impl Fn(&Path) -> bool) -> PathBuf`
  — where a new journal goes when the user has not picked a folder: `<documents>/Fenmark`
  (or the pre-rename `<documents>/Mini Diarium` when `is_dir` reports that it already exists),
  or `<app_data>/journals` when no documents directory is available. The caller supplies
  `is_dir`, so the function itself does no I/O. A *preference*, not a
  guarantee: it does not check that the result is writable. The app crate probes it and falls
  back to the `None` form when the preferred location cannot be created or written to.
- `validate_db_filename(name: &str) -> Result<(), String>` — accepts or refuses a journal's
  database filename; it **never rewrites** it, because the caller has already checked that exact
  path on disk. Refuses everywhere: an empty name, `.`/`..`, `/` and `\`, control characters,
  and more than 200 UTF-8 bytes (room for SQLite's `-journal`/`-wal` files and the app's
  `.restoring.tmp`/`.staging` files within every filesystem's 255-unit name limit). Refuses on
  Windows only: `< > : " | ? *`, trailing dots and spaces, and the device names (`CON`, `NUL`,
  `COM1`…). The error is exactly `"Invalid journal filename"`, which the frontend's
  `mapTauriError` matches.
- Production database opens require a `SafetyBackupsDir` for pre-migration snapshots. Raw paths are accepted only in test builds with fixture support.
- `registered_paths(journal)` respects the saved folder component. Use `assign_backup_folder` before registration and relocation. `set_user_backups_enabled` uses strict config reads.
- `journal_db_paths(dir, db_filename: Option<&str>) -> Result<(PathBuf, PathBuf), String>` —
  the database path and backups folder (`dir/backups/<stem>`) of a saved journal, with `None`
  meaning `diary.db`. Runs the `validate_db_filename` rules with this host's rule set first,
  because a `config.json` copied from another OS can hold a name that leaves `dir` here
  (`..\x.db`, `C:x.db`). The app builds every live database path from saved config through it.
  Only the length cap differs: a saved name may be up to **233** UTF-8 bytes, because versions
  before 0.7.5 registered names longer than 200 bytes. 233 plus the longest sibling suffix
  (`.restoring.tmp-journal`, the SQLite rollback journal of the restore stage) is 255. So
  registration (`validate_db_filename`) caps at 200, use (`journal_db_paths`) at 233.

---

## `backup` — encrypted-journal snapshots

A snapshot is an ordinary encrypted Mini Diarium database written with `VACUUM INTO`, fsync,
and an atomic rename, then verified before it is reported as created. No plaintext and no key
material is ever written to the backups directory. Reached at the `backup` root; the
`policy` / `store` / `manifest` sub-modules are also public, since the policy layer is the
reusable half.

**Replaces** the pre-TODO-0098 surface (`MAX_BACKUPS`, `create_backup`, `rotate_backups`,
`backup_and_rotate`), which is gone. Retention is now tiered, so no single `MAX_BACKUPS`
number describes it.

### Entry points
- `create_snapshot(db, &BackupContext, SnapshotTrigger) -> Result<SnapshotOutcome, String>` —
  applies the dedup/interval rules, writes and verifies if needed, then applies retention.
  Retention runs even when the snapshot is skipped.
- `list_snapshots(backups_dir) -> Result<Vec<SnapshotMeta>, String>` — newest first. Needs
  **no key and no open journal**: it reconciles the manifest against the directory and
  describes anything new from the snapshot's plaintext columns.
- `backup_health(backups_dir, db_path) -> BackupHealth` — aggregate state for a health
  indicator. Like `list_snapshots`, needs **no key and no open journal**: `db_path` is only
  `stat`ed, for the storage budget and to tell "never backed up yet" (normal) from "the
  journal's directory is gone" (broken).
- `FailureRecord::new(app_data_dir, journal_id, backups_dir)` with `observe(&result, trigger)`,
  `latest()` and `clear()`: the last failed user backup, in app data. Each `backups_dir` has its
  own record. `FailureRecord::forget_journal(app_data_dir, journal_id)` removes all records of a
  journal. `backup_health` cannot know about a failure when the backups directory is not
  writable, because the manifest is in it. Add the record with
  `BackupHealth::with_recorded_failure(record.latest())`. Call `observe` under the lock that
  serializes backups and the removal of a journal.
- `verify_snapshot_file(db, backups_dir, file_name) -> Result<SnapshotMeta, String>` —
  re-checks one snapshot against the live master key and persists the result. A snapshot that
  fails is **reported, not deleted**: it may still be readable with the credential it was
  taken with.
- `delete_snapshot(backups_dir, file_name) -> Result<(), String>` — deletes the file and its
  record. The name is validated against the engine's naming rule first, so a caller cannot
  address anything outside the backups directory (snapshot names arrive from the frontend).
- `create_pre_v3_snapshot(db, backups_dir) -> Result<String, String>` — the reduced form for
  v1/v2 journals, which have no auth slots to verify against.

### Relocation (`backup::relocate`, re-exported at the `backup` root)

Moves an existing backups directory tree when the journal it belongs to moves (TODO-0098
Task 5.1) — what keeps `change_diary_directory` from silently stranding a journal's history at
the old location.

- `relocate_backups(old_dir: &Path, new_dir: &Path) -> Result<(), String>` — copies every
  snapshot from `old_dir` to `new_dir` (skip-don't-clobber on a same-name collision, byte-length
  verified after each copy), merges the two directories' manifests so no snapshot's
  `trigger`/`verified`/`sqlite_change_counter` is lost or silently re-adopted as `Adopted`, and
  only then removes `old_dir` — the one irreversible step, always last. A no-op when `old_dir`
  does not exist, which is also what makes a retry after a partial failure safe: nothing is
  deleted from `old_dir` until every file has copied successfully and the merged manifest is
  durable at the destination. Both paths are the *nested* backups directory a journal actually
  uses (`{journal dir}/backups/{db stem}`), the same value `BackupContext::backups_dir` holds —
  not the flat `{journal dir}/backups` parent.

### Inspection (`backup::inspect`, re-exported at the `backup` root)

Reading a snapshot **without** adopting it as a journal. The distinction matters because a
snapshot is an ordinary openable database: opening one the normal way writes to it
(`update_slot_last_used` alone is enough), which destroys the restore point being examined.

- `open_snapshot_file(backups_dir, file_name, SnapshotCredential) -> Result<DatabaseConnection, String>`
  — validates the name like `delete_snapshot` does, then opens the snapshot
  `SQLITE_OPEN_READ_ONLY`. **No migration runs** and nothing is registered; the caller owns
  the returned connection and dropping it zeroizes the key.
- `check_snapshot_credentials(backups_dir, file_name, live_db_path) -> Result<SnapshotCredentialReport, String>`
  — needs **no key**: auth-slot rows are plaintext. Answers "will today's password open this
  snapshot?" before the user is asked to type one (finding B-11).
- `list_snapshot_entries(db) -> Result<Vec<SnapshotEntry>, String>` — id, date, title, and a
  200-character preview only. Adapts to the snapshot's schema version, since `preview_enc`
  (v12) and `locked` (v13) are absent from exactly the pre-migration snapshots that matter
  most.
- `open_snapshot_readonly(path, SnapshotCredential)` / `compare_snapshot_credentials(snapshot_path, live_db_path)`
  — the same two operations addressed by path rather than by name.
- `SnapshotCredential::{Password(String), PrivateKey([u8; 32]), AutoKey([u8; 32])}` —
  zeroize-on-drop, and its `Debug` prints the variant only.
- `SnapshotEntry { id, date, title, preview }`
- `SnapshotCredentialReport { snapshot_slot_types, live_slot_types, differs_from_live, compared }`
  — `compared: false` means the live journal could not be read, which makes
  `differs_from_live` moot rather than merely `false`.

### Whole-journal restore (`backup::restore`, re-exported at the `backup` root)

Rolls the live journal back to a snapshot: a `PreRestore` safety snapshot of the current
state first, then an atomic file swap (the same write-then-rename primitive `store` uses for
*taking* a snapshot, aimed the other direction), then a reopen that migrates the result if the
restored snapshot predates the current schema.

- `restore_from_snapshot(db: DatabaseConnection, &BackupContext, source: &Path, file_name) -> RestoreOutcome`
  — takes the live connection **by value**: owning it proves nothing else can reach the
  journal while the file underneath it is being replaced. No credential is asked for —
  `change_password` re-wraps the master key rather than re-encrypting entries, so the key the
  live connection already holds is the key every snapshot since the last master-key rotation
  was encrypted with. The pre-check refuses (with the fixed message
  `ERR_RESTORE_OLDER_KEY_FORMAT`, before any write) a snapshot whose
  `master_key_generation` is lower than the live journal's, and a snapshot that holds a
  password slot in the original layout. Per-entry restore still reads both.
- `RestoreOutcome { db: Option<DatabaseConnection>, safety_snapshot: Option<SnapshotMeta>, restored: bool, error: Option<String> }`
  — deliberately not a `Result`: every path (success, an aborted attempt, or a rolled-back
  failure) hands back a connection the caller should reinstall. `db` is `None` only in the
  unrecoverable case where neither the restored file nor the safety snapshot could be
  reopened; the safety snapshot's file name is still included so there is always something to
  act on.

### Per-entry restore (`backup::restore_entries`, re-exported at the `backup` root)

Copies individual entries out of an already-open inspection connection (see Inspection above)
and into the live journal, in-process — no plaintext ever touches disk.

- `list_snapshot_entries_with_status(snapshot_db, live_db) -> Result<Vec<SnapshotEntryDiff>, String>`
  — the same fields `list_snapshot_entries` returns, plus an `EntryMatchStatus`. Matched by
  date + title (entry ids are not stable across databases — each database assigns its own
  AUTOINCREMENT sequence), falling back to "another blank-titled live entry on the same date"
  when the title itself is blank. `word_count` — already an unencrypted column — stands in for
  "how much content survived", so the comparison costs no decryption beyond what listing the
  snapshot and reading the live day's entries already do.
- `restore_entries_from_snapshot(live_db, snapshot_db, entry_ids: &[i64]) -> Result<RestoreEntriesOutcome, String>`
  — never overwrites: every entry is a fresh `INSERT`, so a date that already holds live
  entries gets an additional one alongside them. `image-id://N` refs are resolved by id against
  the *snapshot's* image store into `data:` URIs before the text crosses into the live
  database, where those ids name something else entirely; a ref the snapshot cannot resolve
  is dropped (the whole `<img>` tag), never passed through. Tags are restored by decrypted name, sidestepping the
  fingerprint mismatch a live-keyed comparison would hit. A restored entry is never locked,
  regardless of the snapshot's own `locked` flag.
  Attachments (schema v14+ snapshots) are copied blob-by-blob into the live store, re-linked
  under their decrypted names, and inline `data-attachment-ref` ids are remapped to the live
  ids; a ref with no matching attachment is dropped.
  Each entry (blobs, refs, row, links, tags) is restored as one write unit: an entry that
  fails leaves nothing in the live journal. The batch is not one unit: the call stops at the
  first failing entry and returns `Ok` with a partial outcome — the entries restored before it
  stay (`restored_ids`), the failing one is reported in `failed`, and the entries after it are
  not tried. A duplicate id in `entry_ids` is restored once. A later call with an id from
  `restored_ids` adds a second copy. `Err` means nothing was restored.
- `EntryMatchStatus::{Missing, ShorterInLive, Present}`
- `SnapshotEntryDiff { id, date, title, preview, status }`
- `RestoreEntriesOutcome { restored_ids: Vec<i64>, failed: Option<RestoreFailure> }` — snapshot ids
- `RestoreFailure { entry_id, error }` — the snapshot id of the entry that stopped the restore

### Types
- `BackupContext::user(db_path, dir, app_version, retention)` or `BackupContext::safety(db_path, dir, app_version, protected)` — `db_path` is required
  because the SQLite change counter lives in the live file's header and cannot be read
  through an open connection.
- `SnapshotOutcome::{Created(Box<SnapshotMeta>), Skipped(SkipReason)}`, `SkipReason::{Unchanged, TooSoon}`
- `SnapshotTrigger::{Unlock, Lock, Migration, Destructive(Cow<'static, str>), Manual, PreRestore, Adopted}`
  — `SnapshotTrigger::destructive(&'static str)` constructs the `Destructive` variant without
  allocating. `Adopted` marks a pre-upgrade file whose original trigger is unknowable.
- `SnapshotMeta` — the manifest record (see below).
- `RetentionPolicy` (+ `for_journal_size`), `RetentionDecision { keep, evict, budget_exceeded }`,
  `SnapshotDecision::{Take, Skip}`
- `BackupHealth { snapshot_count, verified_count, total_bytes, budget_bytes, budget_exceeded,
  newest_created_at, oldest_created_at, last_failure, directory_accessible, recent,
  daily_days, weekly_weeks, monthly_months }` — the retention numbers travel with it so a UI
  can render the policy as translated text instead of pinning strings to constants.
- `BackupFailure { at, trigger }` — deliberately carries **no message**: it is persisted in
  the plaintext manifest, where an arbitrary I/O error string is the easiest way to leak a
  filesystem path by accident. The underlying error is in the log at `warn`.
- `Manifest { schema_version, snapshots, last_failure }`, `MANIFEST_FILE`,
  `MANIFEST_SCHEMA_VERSION` — `last_failure` is `#[serde(default)]`, so manifests written
  before it stay readable.
- `SnapshotStore` trait (`list`, `write`, `read`, `delete`, `stat`) + `FsSnapshotStore`,
  `StoredSnapshot` — the storage boundary, so retention is reusable against other backends.

### Naming
- `is_snapshot_file_name(&str) -> bool` and `SNAPSHOT_PREFIX` — the engine's file-naming rule,
  exported so a consumer can *recognise* a snapshot without duplicating the `"backup-"`
  literal. The app uses it to refuse registering a snapshot as a journal: a snapshot is an
  ordinary openable database, and opening one as a journal writes to it, destroying the
  restore point. Recognition only — snapshot names are still produced solely inside `store`.

### Pure policy (no I/O, no clock — `now` is always a parameter)
- `plan_retention(&[SnapshotMeta], &RetentionPolicy, now) -> RetentionDecision`
- `should_snapshot(&[SnapshotMeta], &SnapshotTrigger, current_change_counter, &RetentionPolicy, now) -> SnapshotDecision`
- `summarize_health(&[SnapshotMeta], &RetentionPolicy, last_failure, directory_accessible) -> BackupHealth`
- Constants: `RECENT_SNAPSHOTS`, `DAILY_DAYS`, `WEEKLY_WEEKS`, `MONTHLY_MONTHS`,
  `MIN_AUTOMATIC_INTERVAL_SECS`, `MIN_STORAGE_BUDGET_BYTES`

### `manifest.json` — the core↔consumer interchange point

A **plaintext** sidecar in the backups directory, and therefore a privacy boundary as much as
a data structure. `SnapshotMeta` fields:

| Field | Notes |
|---|---|
| `file_name` | Generated `backup-*.db` stamp. A file name, never a path. |
| `created_at` | RFC 3339 UTC. |
| `trigger` | `SnapshotTrigger`, `snake_case`; `Destructive` serializes as `{"destructive": "<op>"}`. |
| `byte_size` | |
| `sqlite_change_counter` | `Option<u32>`. **Must be persisted, never read back from a snapshot** — `VACUUM INTO` rebuilds the database, so the copy's counter is unrelated to the source's. |
| `db_schema_version`, `app_version`, `entry_count`, `entry_date_range` | All `Option`; read without a key. |
| `auth_slot_types` | **Types only** (`password`/`keypair`/`auto`). Slot *labels* are user-chosen and must never appear. |
| `verified` | "The live master key was confirmed to decrypt this snapshot", **not** "we know what is inside". |

It must never carry entry content, entry titles, tag names, journal names, auth-slot labels,
or any filesystem path. Enforced by `test_manifest_contains_no_user_content`. A missing or
corrupt manifest is rebuilt from a directory scan rather than erroring.

---

### User-selected folder (`backup::external`; `ExternalStore` and `is_external_location` are also at the `backup` root)

User backups in `<selected folder>/fenmark-<journal id>/`. Decisions and limits:
[ADR](../../docs/decisions/2026-12-user-backup-folder.md). The caller must do every call that
takes `&dyn StoreIo` without journal locks and with its own time limit, because the folder can hang.

- `ExternalStore::new(app, journal_id, selected) -> Result<Self, String>` — no I/O. A separate type
  from `UserBackupsDir`, so an external path cannot reach the functions for local folders.
  `dir()` is the folder in the external place, `outbox()` the local folder of the waiting backups.
- `StoreIo`, `Step`, `RealIo` — progress, cancellation and the test seam. `CopyStatus` — result
  category; `message()` is path-free and part of the `mapTauriError` contract.
- `validate_folder` (returns `FolderWarning`s), `prepare_store(store, rebuild, io)` — setup. The only
  functions that create or adopt a store. `ERR_STORE_NEEDS_REPAIR` asks the caller for `rebuild`.
- `stage_snapshot(db, store, db_path, app_version, trigger)` — writes to the local outbox with the
  same rules as `create_snapshot`. Local I/O only, so the caller may hold journal locks.
- `list_catalog`, `catalog_overview`, `pending_count`, `catalog_reveal_name`, `catalog_health` —
  local data only. The results carry no path.
- `waiting_count(store) -> Result<usize, String>` — `pending_count` for a decision to delete: an
  unreadable catalog or outbox is an error. `forget_local` deletes these backups, so its caller
  must have the user's consent. `clean_unregistered` keeps them.
- `publish_pending(store, db_path, retention, io) -> CopyStatus` — copies the outbox, matches the
  catalog with the folder and applies retention.
- `store_answers`, `delete_external`, `clear_external`, `forget_local`, `clean_unregistered` —
  availability and removal. Only owned file names are deleted, never the store folder.
- `stage_for_read(store, file_name, io) -> Result<StagedSnapshot, String>` — a hash-checked local
  copy, removed on drop. Restore, inspection and verification open only this copy.
  `verify_staged`, `record_details`, `clean_staging` belong to it.
- `FolderChange::{begin, copy_new, commit, clean_old, roll_back}` with `BackupLocation`,
  `ChangeOptions`, `ChangeReport` — a change of the location. `commit` saves the setting between the
  copy and the cleanup, so a crash never loses a backup.

The external `manifest.json` is a separate, reduced format: journal ID, and per file the name, date,
trigger, size and SHA-256. It has no counts, date ranges, versions or sign-in types.

Config: `config::set_user_backups_dir(dir, id, folder)`, `config::default_store_on_return(dir, id)`,
`config::external_store(app, journal)`, `config::is_portal_path(path)`.

### Journal recovery (`backup::recovery`)

- `stage_recovery(app, source, io) -> Result<StagedRecovery, String>` — copies the source to app
  data. The only step that reads the source; nothing writes to it.
- `StagedRecovery::check(app) -> Result<PreparedRecovery, String>` — checks the copy. `info()` returns
  `RecoveryInfo { created_at, sign_in_types, require_all_auth }`. `local_key()` returns the device key
  for a journal without other sign-in methods: only for the new registration, never for IPC or a log.
- `publish_recovery(&PreparedRecovery, folder, filename, io) -> Result<PathBuf, String>` — writes the
  new journal and never replaces a file. The caller registers it.
- The `ERR_*` constants are part of the `mapTauriError` contract.

---

## `job` — cancel signal and progress of an import or export

- `JobControl` (`Default`): `cancel() -> bool` (`false` when the job already commits), `is_cancelled`,
  `check` (fails with `ERR_CANCELLED`), `begin_commit`, `progress`, and the setters for the counters.
  Exactly one of `cancel` and `begin_commit` wins.
- `JobProgress { bytes_read, bytes_total, entries_done, entries_total }`. `entries_total` is 0 when it is
  not known.
- `ERR_CANCELLED` is part of the `mapTauriError` contract.

The app admits one job at a time and cancels it before the journal locks (`commands/jobs.rs`).

---

## `export` — export run and print writer

The `export::{html, json, markdown}` sub-modules are sealed (`pub(crate)`).

- `run_filtered_export(plugin, file, &EntryFilter, Arc<dyn ExportJournal>, Arc<JobControl>) -> Result<usize, String>`:
  the only way to write an export file. It writes to a temporary file next to the target and replaces the
  target at the end. After an error or a cancel the target is unchanged. The exception is an error while
  the files in `assets/` are moved, which the message reports. A write to the journal during the export
  ends it.
- `ExportJournal` — the caller implements it: `with_journal` gives the journal for one step and fails if
  another session is open, and `check_destination` refuses paths of the journal and its backups.
- `run_export(plugin, &ExportRequest, journal, job)` — the same with `ExportRequest { file, date_from, date_to }`.
  The benchmarks compile against it in old and new versions, so its fields must stay.
- `ExportHandle` — what an exporter gets: `next_entry() -> Result<Option<ExportEntry>, String>`,
  `write(text)`, `check()`, `fail(error)`. The first error stays, also when the exporter ignores it.
- `ExportEntry { entry, tags, attachments, day_position, day_entries }`. Attachments have names, types and
  sizes, never bytes. Pictures are `data:` URIs in the text.
- `generate_print_html(entries, tags, attachments, generated_at, labels)`, `PrintLabels`,
  `AttachmentsMap` (= `HashMap<i64, Vec<AttachmentSummary>>`, from `db::get_attachments_map`)
- Inline `<span data-attachment-ref="N">` refs are rewritten before HTML→Markdown conversion: to
  `[name](assets/attachment-<n>-<name>)` links (Markdown with assets), `📎 name` (inline Markdown, print).

---

## `import` — import run

- `ImportRun::start(plugin, path, Arc<JobControl>) -> Result<ImportRun, String>` starts the reading
  thread. `store(&db, Unreadable) -> Result<ImportResult, String>` stores all entries as one write unit:
  after an error or a cancel the journal is unchanged. Release the journal before you drop the run, because
  the drop can wait for the reading thread.
- `Unreadable::{Refuse, LeaveOut { note }}` — what happens with a picture that cannot be read.
- `ImportResult { entries_imported, entries_skipped, pictures_skipped: Vec<SkippedPicture> }`,
  `SkippedPicture { entry, date, picture }` (numbers from 1)
- `ImportReader` and `EntrySink::add(entry)` — what an importer gets. `add` takes an
  `ImportedEntry { entry, tags }`, or a `DiaryEntry` without tags. `store` creates missing tags. `add` checks the date, removes
  foreign attachment and image refs and all HTML that the editor cannot store, and counts the words.
  Importers do not check or skip bad dates themselves.
- **`test-support` only**: `ImportReader::from_bytes`, `collect_entries`

The parsers and their serde structs are `pub(crate)`; consumers import through the plugin registry
(`plugin::register_all` wires the builtin importers).

---

## `plugin` — import/export plugin runtime

- `PluginRegistry` (+ `new`, `register_importer`, `register_exporter`, `list_importers`,
  `list_exporters`, `find_importer`, `find_exporter`)
- `PluginInfo`
- `ImportPlugin::import(ImportReader, EntrySink)`, `ExportPlugin::export(ExportHandle)` — both run without
  the key. `Ok` means that the work is complete.
- `register_all` (re-export of `builtins::register_all`)
- `PluginDetails`, `PluginKind`, `PluginFailure`, `PluginError` (`code()` for logs, `Display` for the
  screen only)
- `PluginRegistry::{list_all, failures}`. A registry does not change after it is built. `find_*` returns
  an `Arc`: release the lock on the registry before you run the plugin.
- `rhai_loader::build_registry(plugins_dir, app_version)` — built-ins plus all valid scripts. A reload
  builds a new registry and replaces the old one.
- `rhai_loader::validate_script` (+ `ValidatedScript`) — the single check for load, inspection and
  installation
- `rhai_loader::{inspect_script, install_script, remove_script}` (+ `ScriptPreview`, `ReplacedPlugin`) —
  changes to the plugins folder. The caller must put calls in sequence.
- `rhai_loader::{migrate_journal_plugins, ensure_plugins_dir}` — the migration runs once for each app data
  folder (marker file `journal-plugins-copied`). `ensure_plugins_dir` also replaces an old `README_FILE`
- (The 7 concrete builtin plugin structs are `pub(crate)`.)
