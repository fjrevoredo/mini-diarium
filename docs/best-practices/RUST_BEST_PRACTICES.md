# Rust Best Practices

Durable rules and diagnostic habits for Mini Diarium's Rust backend. These are project-specific where encryption, journaling, and Tauri IPC shape the code, but they follow normal Rust practice: type-driven control flow, small modules, explicit error handling, narrow lock scopes, and tests against production code.

This is not a full Rust style guide. Use `rustfmt`, Clippy, and the language's standard naming conventions for routine style. This document covers the rules most likely to prevent security, data-integrity, and maintainability regressions in this codebase.

## Core Rules

### Enforce Security Invariants At The Trust Boundary

Frontend flow can guide users, but Rust commands and database helpers must enforce the invariant. Anything crossing IPC or disk should be treated as untrusted input.

- Multi-auth must verify distinct satisfied auth slot IDs, not just credential count.
- "At least N credentials" is not the same as "all required slots were satisfied."
- Collections representing identities, auth methods, or policy requirements must be checked for duplicates and missing members.
- Policy exceptions must be documented near the code that enforces the exception.

Good current reference:

- `src-tauri/src/commands/auth/auth_core.rs`
- `verify_credentials_and_collect_slots`
- `check_require_all_auth_credential_count`

Diagnostic check:

```powershell
rg -n "verify_credentials_and_collect_slots|Duplicate credential|check_require_all_auth_credential_count" src-tauri/src/commands/auth
```

### Prefer Typed Modes Over Boolean Policy Flags

When a command has multiple behavior paths, use an enum instead of booleans.

- Use `UnlockMode::Password`, `UnlockMode::Keypair`, `UnlockMode::AllMethods`.
- Keep exceptional paths, such as `unlock_diary_auto`, separate if their policy differs.
- Put policy comments beside the exceptional code path, not only in external docs.

This is standard Rust design: make invalid or ambiguous states harder to express. It also prevents shared-helper refactors from applying the wrong policy to a path.

### Centralize Repeated Security-Sensitive Logic

Repeated low-level code should be moved behind a small helper when it touches:

- lock and unlocked-session checks
- encrypted row serialization
- row decryption and UTF-8 validation
- migration ordering
- auth credential verification

Current references:

- `with_unlocked_db` for command DB access
- `ENTRY_SELECT` and `row_to_entry` for entry reads
- `encrypt_for_storage` and `decrypt_utf8` for encrypted row format
- `migrations::apply_pending` for schema migration ordering

Rule:

If two call sites manually repeat decryption, MAC validation, migration ordering, or unlocked-session checks, consider a helper before adding a third. Keep the helper small and name the invariant it enforces.

### Do Not Swallow Corruption Or Decryption Failures

Encrypted data read failures are real errors, not empty fields.

- Return an error if ciphertext decrypts incorrectly.
- Return an error if decrypted bytes are not valid UTF-8.
- Do not use `filter_map(Result::ok)` for encrypted data reads.
- Do not replace unreadable encrypted fields with `""`.

Diagnostic check:

```powershell
rg -n "filter_map\\(|unwrap_or_default\\(|from_utf8" crates/mini-diarium-core/src/db/queries
```

Review every match in encrypted data paths.

### Keep Storage Format Helpers Near The Query Boundary

Application code should not know ciphertext blob layout or encryption error mapping.

- Entry and tag writes should call shared encryption helpers.
- Entry and tag reads should call shared decryption helpers.
- Keep labels in helper errors so failures identify the logical field, not just "decrypt failed."

Current references:

- `crates/mini-diarium-core/src/db/queries/mod.rs`
- `crates/mini-diarium-core/src/db/queries/entries/` (split into `insert.rs`, `update.rs`, `read.rs`, `timeline.rs`)
- `crates/mini-diarium-core/src/db/queries/tags.rs`

### Compose Multi-Step Writes Under One Write Unit

Core write primitives do not open their own transaction. Compose them under `with_write_transaction`, so the outermost operation owns the transaction and multi-step operations stay atomic.

- Do not write `BEGIN` / `COMMIT` / `ROLLBACK` by hand in `db/queries` or `backup/`. The helper nests as a `SAVEPOINT` when a unit is already open and rolls back on an error or a panic. Migrations keep `run_migration_transaction`.
- Keep a primitive (for example `link_attachment`, `upsert_attachment_blob`) `pub(crate)`. A public write must be atomic alone and must enforce the rules for the rows it touches.
- If test fixtures or benches need a primitive that skips those rules (for example `insert_entry` / `update_entry`, which skip the lock and the image links), export it at the façade only under `#[cfg(any(test, feature = "test-support"))]`, never in the default build. Only a non-test build (`cargo build --workspace`) enforces that gate: `cargo test` and `cargo clippy --all-targets` unify `test-support` into core.
- Enforce entry rules (the lock, `ERR_ENTRY_LOCKED`) in core, inside the write unit, so that the check and the write cannot be split. The app crate passes the error through; it does not add a second pre-check.
  - Pass `ERR_ENTRY_LOCKED` through unchanged, in core and in the app crate: no `map_err` on a lock-refusal path, and no wrap when the write runs as a nested unit. The frontend's `mapTauriError` matches the string exactly. Only `delete_entry_if_empty` maps it, and only that error, to `Ok(false)`, because its auto-lock and app-close callers cannot show an error. Structured error codes are TODO-0139. Guard: `test_lock_error_is_exact_inside_an_outer_write_unit` in `crates/mini-diarium-core/src/db/queries/entries/lock.rs`.
- Do not run a journal-wide GC (`cleanup_orphaned_images`, `cleanup_orphaned_attachments`) between storing a blob and linking it in the same unit. A nested unit sees the parent's uncommitted rows, so the GC deletes the parent's not-yet-linked blobs. Skipping GC in nested units is not the fix: every restore insert is nested, so GC would never run there. `test_restore_keeps_shared_blobs_and_leaves_no_orphans` guards the restore sequence.
- Propagate errors from a nested unit with `?`. If SQLite rolls back the whole transaction (for example `SQLITE_FULL`), a caller that swallows the error and keeps writing commits those writes in autocommit mode.
- Never open a raw transaction on a connection that can reach `with_write_transaction`. Migrations are safe because they run on a handle that is not yet installed. The helper counts the units it opened and refuses to write when SQLite's state does not match that count: a transaction it did not open, or a unit whose transaction SQLite already rolled back.

Current references:

- `crates/mini-diarium-core/src/db/queries/transaction.rs`
- `crates/mini-diarium-core/src/backup/restore_entries.rs` (one unit per restored entry)

### Keep Migrations Linear And Auditable

Migration ordering has one owner.

- Add new migrations under `crates/mini-diarium-core/src/db/schema/migrations/`.
- Register each new pending migration in `apply_pending`.
- Open paths should call `apply_pending` instead of hand-listing every migration. Legacy bootstrap migrations may be exceptions, but the exception should be obvious and tested.
- Expensive or data-rewriting migrations need explicit rollback/back-up reasoning.
- DDL-only migrations can rely on SQLite transaction rollback only when this is documented.
- Every `SCHEMA_VERSION` bump decides forward compatibility: the migration step and `create_schema` must both set or delete `db_settings.min_reader_version`, and the tripwire test in `db/schema/compat.rs` must be updated. Only a migration an older app can safely ignore while writing may keep older readers in; when in doubt, delete the marker. See the checklist in `db/schema/compat.rs` and `docs/decisions/2026-09-schema-forward-compatibility.md`.
- New open paths call `ensure_journal_readable` / `ensure_backup_readable` directly after opening the file, before any write or credential work.

Diagnostic check:

```powershell
rg -n "migrate_v[0-9]_to_v[0-9]" crates/mini-diarium-core/src/db/schema src-tauri/src/db
```

Unexpected direct calls outside migration plumbing need review.

### Keep Lock Scope Small And Obvious

Mutex guards should be scoped so the reader can see when they are released.

- Clone path/config values out of state before opening databases or doing file I/O.
- Read and validate input files before taking the journal mutex. When a command takes the mutex again, it checks the connection's `session_id()` (not the path) and uses the handle under the same guard: `with_same_session` (`add_entry_attachment_inner`, plugin export assets).
- Drop DB guards before backup rotation, menu updates, or event emission.
- Do not hold locks across async work.
- Avoid changing user-facing lock errors casually; frontend sanitization may map those strings.
- A poisoned mutex never blocks a lock path. The lock primitive (`take_connection_and_snapshot`) recovers every guard with `PoisonError::into_inner`, drops the connection without a snapshot when any guard was poisoned, and clears the `db` poison once the value is `None`. A teardown path that cannot fail (such as `close_inspection`) recovers and clears poison the same way. Ordinary commands may still return `"Journal state lock failed"` on poison; only the paths that remove secrets from memory must not.

Current DB-only command pattern:

```rust
with_unlocked_db(&state, |db| {
    // query or mutate db
    Ok(result)
})
```

### Preserve Secret Hygiene

Passwords, private keys, and master keys must not be logged, serialized, or stored in plaintext.

- Use `Zeroizing`, `ZeroizeOnDrop`, or explicit `zeroize()` for secret buffers where practical.
- Do not print raw crypto, SQLite, or path errors directly to user-facing UI.
- Keep plaintext diary content only in memory and encrypted at rest.
- Prefer local logs for operational context, not secret material.

### Prefer Pure Command Cores For Testability

Tauri command wrappers are integration glue. Important behavior should live in a production helper that can be tested without a full Tauri app harness.

Good examples:

- `lock_diary_inner`
- `remove_auth_method_inner`
- `list_auth_methods_inner`
- `verify_credentials_and_collect_slots`

Rule:

Do not test a reimplemented guard. Test the real helper or production query path.

### Treat Large Rust Files As Design Smells

Line count is not architecture, but very large Rust files usually mean too many responsibilities, hidden policy coupling, or tests that are hard to diagnose. Use file size as an early review signal.

Soft limits trigger a split review:

- normal production modules: 300 lines
- command, query, migration, import, export, or plugin modules: 400 lines
- focused test modules: 500 lines

Hard limits require an explicit justification in the PR or a split plan:

- normal production modules: 500 lines
- command, query, migration, import, export, or plugin modules: 650 lines
- focused test modules: 800 lines

Acceptable exceptions:

- generated files
- dense data fixtures
- compatibility migrations that are safer to keep as one auditable unit
- temporary refactor bridges with a documented removal gate

When a file crosses the soft limit, first look for a responsibility split that matches the domain boundary: command wrapper vs. command core, query helper vs. schema/migration, parser vs. formatter, registry vs. execution, or test fixture vs. assertions.

Diagnostic check — scan **all three** workspace members (the app crate at `src-tauri/`, the
business layer at `crates/mini-diarium-core/`, and the crypto crate at
`crates/mini-diarium-crypto/`); scanning only `src-tauri\src` misses every core and crypto
module:

```powershell
Get-ChildItem src-tauri\src, crates\mini-diarium-core\src, crates\mini-diarium-crypto\src -Recurse -Include *.rs |
  Where-Object { $_.FullName -notmatch '\\target\\|\\generated\\' } |
  ForEach-Object {
    $lines = (Get-Content $_.FullName).Count
    if ($lines -ge 300) { "{0,5} {1}" -f $lines, $_.FullName }
  } |
  Sort-Object -Descending
```

### Keep Compatibility Shims Explicit

Legacy migration shims and deprecated fields are acceptable when they protect existing users, but they need a removal gate.

- Document why the shim exists.
- Keep the migration idempotent.
- Add or keep a regression test for the legacy input shape.
- Record the release boundary before deleting compatibility code.

Current example: legacy `require_all_auth` config migration into `db_settings`.

### Choose A Journal Fixture By Behavior

Choose the smallest fixture that still exercises the property under test. The [core API](../../crates/mini-diarium-core/API.md) documents the test-only helpers.

| What the test must prove | Setup |
| --- | --- |
| Query or business logic on one open connection | Use a fresh encrypted in-memory `db::test_journal()` per test. |
| File persistence, snapshot contents, deletion, or password reopen | Use `db::test_password_journal(path)` in a temporary directory. Reopen through the real API with `db::fixture_password()` in the same process. |
| Production password creation, authentication policy, rotation, upgrades, or KDF parameters | Use production constructors and the credentials or legacy slots the scenario requires. |

The file fixture uses the minimum supported password cost. Its generated password is shared within one test process. Each journal has its own salt and master key. Tests that distinguish credentials need separate credentials. Keep fixture helpers behind the test gate and avoid hard-coded passwords in shared setup. Never exclude a production file from CodeQL to silence fixture alerts.

For lease tests, set the deadline deterministically and exercise the real renewal and expiry paths. Assert the new deadline, cancellation, and admission of the next job. A short sleep can outlast a live lease on a busy runner.

## Regression Checklist

Run these before accepting Rust backend refactors:

```bash
cargo test --workspace
bun run check
```

For focused diagnosis (`--workspace` filters across all three crates by name; `queries` and
`schema` live in the `mini-diarium-core` crate, while the `auth` method tests live in the
`mini-diarium-crypto` crate — the `auth` filter also matches core's `slot_tests`):

```bash
cargo test --workspace auth
cargo test --workspace queries
cargo test --workspace schema
```

## Review Questions

Ask these during Rust reviews:

- Does the backend enforce the invariant, or does it trust frontend shape?
- Does a helper check distinct identity where identity matters, not just count or type?
- Can a duplicated credential, duplicated row, or missing row bypass the intended rule?
- Does an encrypted read fail closed?
- Does a multi-step write run under one `with_write_transaction` unit, and does core (not the command) check the entry lock?
- Is migration ordering centralized?
- Are stale compatibility shims documented with a removal gate?
- Did a file move leave living docs pointing to dead paths?
- Are tests calling production helpers rather than copies of production logic?
- Is any Rust file past the soft limit, and if so, is the current responsibility boundary still defensible?
