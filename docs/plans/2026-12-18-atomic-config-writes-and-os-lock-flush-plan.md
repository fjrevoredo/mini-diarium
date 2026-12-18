# Atomic config writes and OS-lock flush

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
- Template: simple
- Tracking: tracked (project convention)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-18 01:48 UTC
- State: All 6 tasks completed and verified after Astra 6.3 plan and implementation reviews.
- Green / Red: bun run pre-commit 16/16 passed (80.4% patch coverage; 100% frontend; clippy/fmt/type-check/lint clean)
- Next runnable: none
- Live environment: none
- Next IDs: Task 7; DEC-002
- Risks: Local Windows run cannot verify Unix 0600 tests or Linux-authoritative CRAP gate; CI verifies macOS/Linux.
- Stop: done — TODO-0182 and TODO-0170 implemented, reviewed by Astra 6.3, and pre-commit passed 16/16.

## Context For A Clean Session

- Repository: `D:/Repos/mini-diarium`, branch `master`, clean at `623edce1`.
- Stack and versions that matter: Rust Cargo workspace (`mini-diarium-crypto`, `mini-diarium-core`, `mini-diarium` app crate in `src-tauri/`), Tauri v2 (`2.13.0`), SolidJS 2 + TypeScript + Vitest frontend (`src/`), `windows-sys 0.61` already in `Cargo.lock`.
- Exact commands:
  - Test (backend): `cargo test --workspace`
  - Test (frontend): `cmd.exe /c bun run test:run`
  - Lint (backend): `cargo clippy --workspace --all-targets -- -D warnings`
  - Lint (frontend): `cmd.exe /c bun run lint`
  - Type-check: `cmd.exe /c bun run type-check`
  - Format check: `cmd.exe /c bun run format:check` and `cargo fmt --all --check`
  - Full pre-commit gate: `cmd.exe /c bun run pre-commit`
  - Build: `cmd.exe /c bun run build` and `cargo build --workspace`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Current `save_config` | Direct `std::fs::write(&config_path, json)` — truncates in place with default permissions (`crates/mini-diarium-core/src/config.rs:73-79`) | `read_file` on `crates/mini-diarium-core/src/config.rs` |
| Existing `Zeroizing` usage in `config.rs` | `read_strict_config` reads raw JSON into `zeroize::Zeroizing` (`crates/mini-diarium-core/src/config.rs:500-503`) | `read_file` on `crates/mini-diarium-core/src/config.rs` |
| Private file creation pattern on Unix | `OpenOptionsExt::mode(0o600)` in `src-tauri/src/commands/auth/auth_slots.rs:26-31` | `rg -n "0o600\|PermissionsExt" crates src-tauri` |
| Directory fsync pattern | `#[cfg(unix)] File::open(dir).sync_all()` in `crates/mini-diarium-core/src/backup/store.rs:514-525` | `read_file` on `crates/mini-diarium-core/src/backup/store.rs` |
| Lock handoff order | `backup_ops → paths → db` in `src-tauri/src/commands/backup_triggers.rs:130-169` (`take_connection_and_snapshot`) | `read_file` on `src-tauri/src/commands/backup_triggers.rs` |
| OS screen-lock callers | `screen_lock.rs:76-85` (Windows `screen_lock_subclass_proc`, Win32 UI thread) and `screen_lock.rs:203-212` (macOS `NSOperationQueue::mainQueue()`, main thread) | `read_file` on `src-tauri/src/screen_lock.rs` |
| Other `auto_lock_diary_if_unlocked` callers | `commands/mod.rs:51` (`BACKGROUND_TASK_FAILED` panic recovery), `commands/auth/auth_journals.rs:390` (`remove_journal`), `commands/auth/auth_journals.rs:469` (`switch_journal`) | `rg -n "auto_lock_diary_if_unlocked" src-tauri` |
| Existing flush-before-exit handshake | `src-tauri/src/exit.rs:76-87` (`app.once("editor-flushed-{id}", ...)` + `app.emit("flush-before-exit", ...)` on a spawned worker thread) + `src/state/exit.ts:10-62` (freezes input via `document.documentElement.inert = true`) | `read_file` on `src-tauri/src/exit.rs` and `src/state/exit.ts` |
| Frontend `journal-locking` / `journal-locked` listeners | `src/state/auth.ts:347-393` (`osFlushPending`, `confirmLock`, `setupAuthEventListeners`) | `read_file` on `src/state/auth.ts` |
| Editor session and persistence | `src/state/editorSession.ts:1-107` (`editorSession`, `drainEditor`, `abortEditorDrain`); `src/components/layout/editor-panel/useEntryPersistence.ts:266-279` (`flushCurrent` captures snapshot synchronously then awaits `writeSnapshot`) | `read_file` on both files |
| Editor save command threading | `save_entry` is `async` via `run_editor_command` → `run_blocking` (`src-tauri/src/commands/entries.rs:113-120`) | `read_file` on `src-tauri/src/commands/entries.rs` |
| Existing unattended lock flush timeout | `LOCK_FLUSH_MS = 1000` in `src/state/auth.ts:248` | `read_file` on `src/state/auth.ts` |

### Hard constraints

1. **Never block the OS UI/main thread on WebView IPC, `state.db`, or thread spawn** (`screen_lock.rs:96`, `screen_lock.rs:157`) — blocking the Win32 message-pump thread or macOS `mainQueue` deadlocks WebView IPC (`save_entry` and event acks) and freezes suspend/lock handling. Pre-start a dedicated OS-lock worker thread at `screen_lock::init` backed by an `mpsc::channel<(&'static str, Instant)>` so the OS callback only computes `deadline = Instant::now() + OS_LOCK_FLUSH_TIMEOUT` and performs a non-blocking `tx.send((reason, deadline))`.
2. **Fail-closed locking with an absolute deadline** (TODO-0170, `security-stance` §6) — capture `deadline = Instant::now() + OS_LOCK_FLUSH_TIMEOUT` (1 s) when the OS event arrives and preserve that exact deadline if the event is queued behind an in-flight lock. Use only the remaining budget for the frontend ack. Skip waiting when emit fails or remaining budget is zero. Wrap each worker iteration in `catch_unwind` + a RAII fail-closed guard that locks `Some(target_session)` and emits `journal-locked` (`save_unconfirmed: true`) on panic, keeping the worker alive. Unavoidable native mutex contention (`backup_ops`/`db`) is distinct from the frontend waiting budget.
3. **Never close a newer session than the one observed by the OS lock** (`backup_triggers.rs:130`, `auth/mod.rs:159`) — bind the flush request, connection handoff (`take_connection_and_snapshot_if_session`), and `journal-locked` event to `target_session: u64`. Preserve the `backup_ops → paths → db` lock order without holding `db` across lock calls. In the already-locked branch, only close any open inspection snapshot (`close_inspection`) without touching `state.db`.
4. **Never add flush-wait to immediate backend locks** (`commands/mod.rs:51` `BACKGROUND_TASK_FAILED`, `auth_journals.rs:390` `remove_journal`, `auth_journals.rs:469` `switch_journal`) — `BACKGROUND_TASK_FAILED` may have a poisoned DB mutex and must fail closed at once; `remove_journal`/`switch_journal` are synchronous Tauri commands where waiting on the WebView would deadlock Windows WebView2.
5. **Never weaken `config.json` permissions or expose `auto_key` in temp files** (TODO-0182, `security-stance` §8) — inspect destination with `symlink_metadata` first; reject symlinks, non-regular files, and read-only destinations (`0o400` on Unix, `FILE_ATTRIBUTE_READONLY` on Windows). Serialize into `Zeroizing<String>`. Create temp files privately (`0o600` on Unix; current-user-only protected DACL via `CreateFileW` on Windows). Close handles before rename or cleanup. Preserve existing restrictive destination DACLs on Windows via `ReplaceFileW`.
6. **Freeze editor input synchronously across OS lock and coordinate with `exit.ts`** (`src/state/auth.ts`, `src/state/exit.ts`) — use a shared ref-counted `acquireInputFreeze()` helper (`src/lib/input-freeze.ts`) so typing cannot slip in after `flushCurrent` captures its snapshot, and a late `exit-cancelled` cannot clear an OS-owned freeze.
7. **No network crates, no custom crypto** (`security-stance` §2) — `rand`, `hex`, `zeroize`, and `windows-sys 0.61` are already in `Cargo.lock`. Any `unsafe` Win32 FFI block in `config/win_atomic.rs` carries an explicit `// SAFETY:` comment.
8. **Preserve all three auto-lock paths** (`security-stance` §6) — frontend idle timer (`App.tsx`), backend OS events (`screen_lock.rs`), and focus-loss lock (`focus-lock.ts`) must all continue to work independently and propagate `journal-locked`.

## Goal

Complete TODO-0182 (atomic, synced, private temp-file writes for `config.json` with destination metadata policy, Windows private temp ACL + `ReplaceFileW` preservation, and cross-platform failure/permission tests) and TODO-0170 (session-bound, fail-closed, timeout-bounded flush-before-lock handshake for OS session lock/logoff/suspend events with synchronous frontend input freeze and real-channel timeout tests).

## Scope

- Atomic `save_config` in `crates/mini-diarium-core/src/config.rs` (with `#[cfg(windows)]` helper module `crates/mini-diarium-core/src/config/win_atomic.rs` using `windows-sys 0.61` already in `Cargo.lock`): destination inspection (`symlink_metadata` rejecting symlinks, non-regular files, read-only files), zeroized serialization, private temp file creation with bounded collision retries (`MAX_TEMP_ATTEMPTS = 16`), `write_all` + `sync_all`, explicit handle close before rename or cleanup, atomic replace (Unix `rename` + best-effort `fsync_dir`; Windows `MoveFileExW` for first creation and `ReplaceFileW` for updates to preserve existing DACLs), and RAII `TempFileGuard` created only after temp-file creation succeeds.
- Cross-platform unit tests in `crates/mini-diarium-core/src/config/tests.rs` covering first creation, updates, Unix `0o600` permissions + `0o400` refusal, symlink/directory refusal, Windows private temp + restrictive DACL preservation + real-FS open-handle replacement failure preserving previous key, and injected write/sync/replace failures leaving previous config/keys intact with zero leftover temp files.
- Session-scoped connection handoff `take_connection_and_snapshot_if_session` in `src-tauri/src/commands/backup_triggers.rs` preserving `backup_ops → paths → db`.
- Backend OS-lock flush-wait coordinator in `src-tauri/src/commands/auth/mod.rs` (`OsLockGate` with `pending_retry` and poison recovery, `wait_for_flush_ack` real-channel helper, `auto_lock_after_flush_core`, `request_os_auto_lock` with fallible thread spawn + immediate-lock fallback + worker fail-closed RAII guard + absolute 1 s deadline) wired from `src-tauri/src/screen_lock.rs` (Windows and macOS).
- Shared ref-counted `src/lib/input-freeze.ts` used by both `src/state/exit.ts` and `src/state/auth.ts`.
- Session-aware frontend `journal-locking` acknowledgement and `journal-locked` handling in `src/state/auth.ts` (handling `{ reason, id, session }` and legacy `string` payloads, synchronous input freeze, non-vetoable flush even when `editorDraining()` is true, emitting `journal-locking-ack-{id}` with `true`/`false`, ignoring stale-session `journal-locked`, and surfacing `save_unconfirmed`).
- Comprehensive backend unit tests (`src-tauri/src/commands/auth/mod.rs`) and frontend unit tests (`src/state/auth.test.ts`, `src/state/exit.test.ts` / `src/lib/input-freeze.test.ts`).
- Archival of TODO-0182 and TODO-0170 in `docs/todo/TODO.md` → `docs/todo/TODO_ARCHIVE.md` and `CHANGELOG.md` entries under `## [Unreleased]`.

## Non-Goals

- Changing `load_config` (`crates/mini-diarium-core/src/config.rs:66`) permissive read/parse fallback behavior (separate key-loss risk if a read/parse error precedes a save; noted as a separate follow-up outside TODO-0182).
- Changing `manifest.json` writes in `crates/mini-diarium-core/src/backup/manifest.rs` (separate subsystem, no keys stored).
- Changing idle-timer or focus-loss auto-lock flows (they already flush before locking; we only add regression verification).
- Adding a new Tauri command for the OS-lock ack (reuse the `app.once` + frontend `emit` event pattern established by `src-tauri/src/exit.rs` and `src/state/exit.ts`).
- Crash-recovery sweeping of orphaned `.config.json.*.tmp` files after `SIGKILL`/power loss (RAII cannot run after abrupt process termination; documented as a known limitation).

## Assumptions

- `windows-sys 0.61` is already in workspace `Cargo.lock` (used by `src-tauri/Cargo.toml:106`), so adding it under `[target.'cfg(windows)'.dependencies]` in `crates/mini-diarium-core/Cargo.toml` adds no new external crate and keeps `scripts/check-no-network.ps1` green.
- Tauri's `core:default` capability already allows frontend `emit()` to backend `app.once()`. Verified by `src/state/exit.ts:36` and `src-tauri/src/exit.rs:80`.
- `executeCleanupCallbacks()` in `src/state/entries.ts` triggers the editor's `flushCurrent` through `saveQueue.ts`, which serializes writes per connection. Verified by `src/CLAUDE.md` Gotcha #10.
- `mini-diarium-core`'s public API (`crates/mini-diarium-core/API.md`) does not change: `save_config` is private and all public `config::save_*` signatures stay identical.

## Open Questions

None.

## Tasks

### Task 1: Implement atomic `save_config` with destination policy and Windows ACL preservation (TODO-0182)

- Status: COMPLETED
- Depends On: none
- Objective: Make `save_config` in `crates/mini-diarium-core/src/config.rs` inspect destination metadata, write and sync a private temp file in `app_data_dir`, atomically replace `config.json` without weakening permissions on Windows/macOS/Linux, clean up temp files on every failure, and cover all cases with cross-platform unit tests.
- Steps:
  1. Add `[target.'cfg(windows)'.dependencies]` for `windows-sys = { version = "0.61", features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Authorization", "Win32_Storage_FileSystem", "Win32_System_Memory", "Win32_System_Threading"] }` to `crates/mini-diarium-core/Cargo.toml`.
  2. In `crates/mini-diarium-core/src/config/win_atomic.rs` (`#[cfg(windows)]`), implement with explicit `// SAFETY:` comments:
     - `create_private_temp_file(path: &Path) -> std::io::Result<File>`: queries current process token user SID, builds a protected current-user-only DACL (`D:P(A;;FA;;;<SID>)`) via `ConvertStringSecurityDescriptorToSecurityDescriptorW`, and creates the file with `CreateFileW` (`GENERIC_WRITE`, share mode `0`, `CREATE_NEW`, `FILE_ATTRIBUTE_NORMAL`, `&SECURITY_ATTRIBUTES`).
     - `replace_file(temp: &Path, dest: &Path, dest_existed: bool) -> std::io::Result<()>`: uses `ReplaceFileW(dest, temp, null, 0, null, null)` (flags `0` — never `REPLACEFILE_IGNORE_MERGE_ERRORS`, which would allow replacement without preserving ACLs, and never unsupported `REPLACEFILE_WRITE_THROUGH`) when `dest_existed` is `true`, and `MoveFileExW(temp, dest, MOVEFILE_WRITE_THROUGH)` when `dest_existed` is `false` (no clobber).
  3. In `crates/mini-diarium-core/src/config.rs`:
     - Add `inspect_destination(config_path: &Path) -> Result<bool, String>` using `std::fs::symlink_metadata`: returns `Ok(false)` on `NotFound`; rejects symlinks, non-regular files, and read-only destinations (`permissions().readonly()`) with clear errors; returns `Ok(true)` for a writable regular file.
     - Add RAII `TempFileGuard` constructed only after temp-file creation succeeds; removes temp file on drop unless disarmed after replace succeeds.
     - Add `create_private_temp_file(dir: &Path) -> Result<(PathBuf, File), String>` with bounded retries (`MAX_TEMP_ATTEMPTS = 16`) generating `.config.json.<16-hex>.tmp`, using `OpenOptionsExt::mode(0o600)` on `#[cfg(unix)]` and `win_atomic::create_private_temp_file` on `#[cfg(windows)]`.
     - Add testable `write_config_atomic_with<W, R>(app_data_dir: &Path, bytes: &[u8], write_and_sync: W, replace: R) -> Result<(), String>`: inspects destination first, creates private temp file wrapped in `TempFileGuard`, runs `write_and_sync(&mut file, bytes)` inside a scope that ALWAYS drops `file` before any `?` returns (closing the handle on Windows before `TempFileGuard` cleanup or replace), calls `replace(&temp_path, &config_path, dest_existed)`, disarms `TempFileGuard`, and runs best-effort `fsync_dir(app_data_dir)` on `#[cfg(unix)]` (documented: post-rename dir fsync is best-effort and cannot roll back an already-committed rename).
     - Update `save_config` to serialize into `zeroize::Zeroizing::new(...)` and call `write_config_atomic_with`.
  4. In `crates/mini-diarium-core/src/config/tests.rs`, add tests (never printing `auto_key` in assertion messages):
     - `test_save_config_first_creation_is_private_and_leaves_no_temp_files` (verifies content, zero leftover temp files, Unix `0o600` mode).
     - `test_save_config_update_preserves_private_permissions_and_replaces_content` (updates existing `config.json` with `auto_key`; on Unix verifies `0o600` for both `0o600` and `0o644` existing files; on Windows sets a custom protected DACL on `config.json` and verifies it is preserved after update).
     - `test_save_config_rejects_readonly_directory_and_symlink_destinations` (read-only `config.json` returns error and preserves previous key; directory at `config.json` returns error; symlink at `config.json` on Unix/when permitted returns error and preserves target; zero leftover temp files in all cases).
     - `test_save_config_write_and_sync_failures_preserve_existing_keys_and_clean_temp_file` (injected partial write + error and sync error via `write_config_atomic_with`; verifies error, previous config + key byte-for-byte intact, zero leftover temp files).
     - `test_save_config_replace_failure_preserves_existing_keys_and_cleans_temp_file` (injected replace failure via `write_config_atomic_with`, plus `#[cfg(windows)]` real-FS tests: (a) holding `config.json` open with `share_mode(FILE_SHARE_READ)` without `FILE_SHARE_DELETE` so `ReplaceFileW` fails, and (b) setting a DACL on `config.json` that denies `READ_CONTROL`/`WRITE_DAC` or fails ACL merge so `ReplaceFileW(..., 0, ...)` fails; in all cases verifies error, previous config + key intact, zero leftover temp files).
     - `test_save_config_first_creation_failure_leaves_no_destination_or_temp_files`.
- Validation: `cargo test --manifest-path crates/mini-diarium-core/Cargo.toml config::tests` passes with all new tests green, `cargo clippy --workspace --all-targets -- -D warnings` is clean, and `scripts/check-no-network.ps1` passes.
- Notes: Affected files: `crates/mini-diarium-core/Cargo.toml`, `crates/mini-diarium-core/src/config.rs`, `crates/mini-diarium-core/src/config/win_atomic.rs`, `crates/mini-diarium-core/src/config/tests.rs`.

### Task 2: Implement session-bound, fail-closed backend OS-lock flush coordinator and tests (TODO-0170)

- Status: COMPLETED
- Depends On: none
- Objective: Add session-scoped lock handoff in `backup_triggers.rs`, add a fail-closed, deadline-bounded OS-lock coordinator with real-channel timeout helper in `commands/auth/mod.rs`, and wire `screen_lock.rs` (Windows and macOS) to use it without blocking the UI thread.
- Steps:
  1. In `src-tauri/src/commands/backup_triggers.rs`, add `take_connection_and_snapshot_if_session(state: &DiaryState, trigger: SnapshotTrigger, expected_session: Option<u64>) -> Option<mpsc::Receiver<()>>` preserving the exact `backup_ops → paths → db` lock order. When `expected_session` is `Some(id)`, only take `state.db` if `db.as_ref().map(|c| c.session_id()) == Some(id)` (leaving a newer session untouched and returning `None`). Have `take_connection_and_snapshot` delegate with `None`.
  2. In `src-tauri/src/commands/auth/mod.rs`:
     - Add `const OS_LOCK_FLUSH_TIMEOUT: Duration = Duration::from_secs(1);`.
     - Add `JournalLockingEventPayload { reason: String, id: String, session: String }`, `JournalLockingCancelledPayload { id: String }`, and extend `JournalLockedEventPayload` with `#[serde(skip_serializing_if = "Option::is_none")] session: Option<String>` and `#[serde(skip_serializing_if = "Option::is_none")] save_unconfirmed: Option<bool>`.
     - Add `wait_for_flush_ack<L, R, E, U>(deadline, register_listener, emit_request, unlisten) -> bool` using a real `mpsc::channel::<bool>()`: registers listener BEFORE calling `emit_request()`, skips waiting if `!emitted` or `remaining.is_zero()`, waits `rx.recv_timeout(remaining) == Ok(true)`, and ALWAYS calls `unlisten(listener)`.
     - Add `lock_diary_inner_for_session(state: &DiaryState, expected_session: Option<u64>) -> Result<bool, String>` using `take_connection_and_snapshot_if_session` (when `expected_session` is `Some(_)`, only closes inspection if it actually took the matching session, avoiding closing a newer session's inspection).
     - Add `auto_lock_after_flush_core(state, deadline, request_flush) -> Result<OsLockOutcome, String>`:
       - Reads `target_session = state.db.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|db| db.session_id())` (dropping the guard immediately).
       - If `None`: calls `crate::commands::backup_inspect::close_inspection(state)` (never touches `state.db`, so a concurrent unlock is never disturbed) and returns `OsLockOutcome::AlreadyLocked`.
       - Calls `state.searches.cancel()`.
       - Installs a RAII `FailClosedGuard` that stays armed through both `request_flush` and `lock_diary_inner_for_session` (disarmed only after the lock attempt and terminal notification succeed), so any panic or error during either flush or lock still attempts `lock_diary_inner_for_session(state, Some(target_session))` and emits a terminal event (`journal-locked` or `journal-locking-cancelled`).
       - Calls `let flush_confirmed = request_flush(target_session, deadline);`.
       - Calls `let did_lock = lock_diary_inner_for_session(state, Some(target_session))?;` and disarms the guard only after the terminal outcome is established and ready to notify.
       - Returns `OsLockOutcome::Locked { session: target_session, flush_confirmed }` when `did_lock`, else `OsLockOutcome::SessionChanged`.
     - Add `pub(crate) struct OsAutoLockWorker { tx: mpsc::Sender<(&'static str, Instant)> }` with `OsAutoLockWorker::start(app: AppHandle<Wry>) -> Result<Self, String>` and `trigger(&self, reason: &'static str)` (which computes `deadline = Instant::now() + OS_LOCK_FLUSH_TIMEOUT` and sends `(reason, deadline)` non-blockingly on `self.tx`).
       - The pre-started worker thread loops on `rx.recv()`, assigns a monotonic `id`, runs `std::panic::catch_unwind(AssertUnwindSafe(...))` around `auto_lock_after_flush_core` wired to `wait_for_flush_ack` (`app.once("journal-locking-ack-{id}")` + `app.emit("journal-locking", payload)` + `app.unlisten`):
         - On `OsLockOutcome::Locked { session, flush_confirmed }`: logs and emits `journal-locked` with `session: Some(session.to_string())` and `save_unconfirmed: (!flush_confirmed).then_some(true)`.
         - On `OsLockOutcome::SessionChanged`: emits `journal-locking-cancelled` with `{ id }` so any frontend input freeze for that request is guaranteed to release.
         - On panic inside `request_flush`: `FailClosedGuard` locks `Some(target_session)` and emits `journal-locked` (if it locked) or `journal-locking-cancelled` (if session already changed), and `catch_unwind` keeps the worker thread alive.
       - Every queued event retains its own original `deadline` from arrival; if a burst arrives for the same session, subsequent events see `AlreadyLocked` and return immediately without waiting.
  3. Update `src-tauri/src/screen_lock.rs` (both `#[cfg(target_os = "windows")]` and `#[cfg(target_os = "macos")]`):
     - Start `OsAutoLockWorker::start(app.clone())` in `init()` and store it in a `OnceLock<OsAutoLockWorker>`.
     - `trigger_auto_lock(reason: &'static str)` only calls `worker.trigger(reason)` (non-blocking channel send, zero mutexes or thread spawning on the Win32 `WndProc` / macOS `mainQueue`). Preserve all `// SAFETY:` comments.
  4. Keep `auto_lock_diary_if_unlocked` unchanged for `BACKGROUND_TASK_FAILED`, `remove_journal`, and `switch_journal`.
  5. Add backend unit tests in `src-tauri/src/commands/auth/mod.rs`:
     - Real-channel `wait_for_flush_ack` tests: `test_wait_for_flush_ack_succeeds_and_unlistens`, `test_wait_for_flush_ack_negative_ack_returns_immediately`, `test_wait_for_flush_ack_times_out_and_unlistens`, `test_wait_for_flush_ack_skips_wait_on_emit_failure`, `test_wait_for_flush_ack_handles_disconnected_channel`, `test_wait_for_flush_ack_ignores_late_ack_and_allows_next_attempt`.
     - Core OS-lock tests: `test_os_lock_waits_for_flush_and_preserves_saved_edit` (uses `save_entry_inner` + `EditorSession`, reopens DB to prove edit survived), `test_os_lock_locks_after_timeout_when_frontend_never_responds`, `test_os_lock_does_not_close_newer_session_unlocked_during_wait`, `test_os_lock_already_locked_closes_inspection_without_disturbing_db`, `test_os_lock_recovers_poisoned_db_mutex`, `test_os_lock_fail_closed_guard_locks_and_notifies_on_flush_or_lock_panic_and_error`, `test_os_lock_queued_event_preserves_original_deadline`.
- Validation: `cargo test --manifest-path src-tauri/Cargo.toml commands::auth::tests` passes with all new tests green, and `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- Notes: Affected files: `src-tauri/src/commands/backup_triggers.rs`, `src-tauri/src/commands/auth/mod.rs`, `src-tauri/src/screen_lock.rs`.

### Task 3: Add ref-counted input freeze and update frontend OS-lock handshake (TODO-0170)

- Status: COMPLETED
- Depends On: 2
- Objective: Freeze editor input synchronously across OS lock without letting `exit-cancelled` clear an OS freeze, coordinate session-aware cleanup and acknowledgement in `src/state/auth.ts`, and test continuous typing, queued saves, manual/unattended lock overlap, and exit cancellation overlap.
- Steps:
  1. Create `src/lib/input-freeze.ts` exporting `acquireInputFreeze(): () => void` (ref-counted over `document.documentElement.inert`, with idempotent release closures so releasing twice never underflows) and `isInputFrozen(): boolean` for testing.
  2. Update `src/state/exit.ts` to use `acquireInputFreeze()` instead of directly saving/restoring `document.documentElement.inert`, so a late `exit-cancelled` cannot unfreeze an active OS lock.
  3. Update `src/state/auth.ts`:
     - Import `emit` from `@tauri-apps/api/event` and `acquireInputFreeze` from `../lib/input-freeze`.
     - Define `type JournalLockingEventPayload = string | { reason?: string; id?: string; session?: string };` and extend `JournalLockedEventPayload` with `session?: string; save_unconfirmed?: boolean;`.
     - Track `osFreeze: { id?: string; release: () => void } | undefined` alongside `osFlushPending`. Release it in `confirmLock()`, `resetForLockedSession()`, `prepareUnlockedSession()`, on `journal-locking-cancelled` (matching `id`), and on listener teardown, so no outcome (session replacement, cancellation, or panic) can strand an input freeze.
     - Register a third listener in `setupAuthEventListeners()` for `journal-locking-cancelled` (`{ id?: string }`): if `osFreeze?.id === payload.id`, release `osFreeze` and clear `osFlushPending`.
     - In the `journal-locking` listener:
       - Parse `reason`, optional `id`, and optional `session`.
       - If `session` is present and `editorSession() !== session`: if `id` is present, emit `journal-locking-ack-${id}` with `false` (do not freeze or flush a different session) and return.
       - Synchronously freeze input via `acquireInputFreeze()` (replacing any prior OS freeze handle), set `osFlushPending = token`, and if `activeLock` is running a manual lock, escalate it (`requireLock(activeLock)`). Do NOT let `editorDraining()` veto the flush.
       - Run `await executeCleanupCallbacks()`. On success (if `osFlushPending === token` and session still matches), clear `osFlushPending = undefined` and set `ok = true`. On catch, keep `osFlushPending`, log warning, set `ok = false`.
       - If `id` is present, emit `journal-locking-ack-${id}` with `ok` (catching emit errors).
     - In the `journal-locked` listener:
       - If `event.payload?.session` is present and `editorSession()` is non-null and `editorSession() !== event.payload.session`, ignore the stale-session lock event!
       - Otherwise release `osFreeze`, call `confirmLock(event.payload?.save_unconfirmed === true)`, and set `background-task-failed` notice when applicable.
  4. Add frontend unit tests in `src/state/auth.test.ts` and `src/lib/input-freeze.test.ts`:
     - `src/lib/input-freeze.test.ts`: nested freezes stay inert until all handles release; double-release is idempotent.
     - `src/state/auth.test.ts`:
       - `journal-locking` with `{ reason, id, session }` freezes `document.documentElement.inert` synchronously before cleanup awaits, runs cleanup, emits `journal-locking-ack-{id}` with `true`, and `journal-locked` unfreezes and locks with `lockNotice() === null`.
       - Cleanup rejection emits `journal-locking-ack-{id}` with `false` and `journal-locked` sets `lockNotice() === 'save-unconfirmed'`.
       - `journal-locked` with `save_unconfirmed: true` sets `lockNotice() === 'save-unconfirmed'` even if `journal-locking` was never delivered.
       - `journal-locking-cancelled` and session replacement (unlocking a new session after freeze acquisition) both release the OS input freeze cleanly so it can never strand the UI.
       - Stale-session `journal-locking` / `journal-locked` does not freeze or reset a newer unlocked session.
       - Overlap with an active manual/unattended lock (`lockJournal()` in flight) and with `exit.ts` (`exit-cancelled` while OS lock freeze is active leaves `document.documentElement.inert === true` until `journal-locked`).
       - Legacy string payload `'os-lock'` still runs cleanup without emitting an ack event.
       - Verify existing idle-timer and focus-loss lock tests still pass (`src/lib/focus-lock.test.ts`, `src/App.test.tsx`).
- Validation: `cmd.exe /c bun run test:run src/state/auth.test.ts src/lib/input-freeze.test.ts src/state/exit.test.ts src/lib/focus-lock.test.ts`, `cmd.exe /c bun run type-check`, and `cmd.exe /c bun run lint` all pass.
- Notes: Affected files: `src/lib/input-freeze.ts`, `src/lib/input-freeze.test.ts`, `src/state/exit.ts`, `src/state/auth.ts`, `src/state/auth.test.ts`.

### Task 4: Update TODOs, CHANGELOG, and security guidance

- Status: COMPLETED
- Depends On: 1, 2, 3
- Objective: Mark TODO-0182 and TODO-0170 done and archive them per `todo-manager`, record both fixes in `CHANGELOG.md`, and update `.agents/skills/security-stance/SKILL.md` §6 if needed so backend OS auto-lock docs stay accurate.
- Steps:
  1. Archive `TODO-0182` and `TODO-0170` from `docs/todo/TODO.md` to `docs/todo/TODO_ARCHIVE.md` with date `(2026-12-18)` following `.agents/skills/todo-manager/SKILL.md`.
  2. Add `### Fixed` entries under `## [Unreleased]` in `CHANGELOG.md` for TODO-0182 and TODO-0170 following `docs/best-practices/POST_TASK_BEST_PRACTICES.md` and `WRITING_STYLE.md`.
  3. Update `.agents/skills/security-stance/SKILL.md` §6 Path B (`screen_lock.rs`) to note `request_os_auto_lock` (bounded flush-before-lock handshake with 1 s upper limit and unconditional fail-closed lock).
- Validation: `TODO-0182` and `TODO-0170` are archived in `docs/todo/TODO_ARCHIVE.md`, `CHANGELOG.md` has both entries under `## [Unreleased]`, and `security-stance` §6 matches the code.
- Notes: Affected files: `docs/todo/TODO.md`, `docs/todo/TODO_ARCHIVE.md`, `CHANGELOG.md`, `.agents/skills/security-stance/SKILL.md`.

### Task 5: Cleanup Intermediate Artifacts

- Status: COMPLETED
- Depends On: 1, 2, 3, 4
- Objective: Remove any temporary files or unintended changes before final verification.
- Steps:
  1. Inspect `git status --short` and `git diff --stat` for temporary documentation, scratch files, debug logs, or unrelated changes.
  2. Remove only unintended artifacts; keep all tests, source changes, TODO archive updates, CHANGELOG entries, and this tracked plan.
- Validation: `git status --short` lists only intended repository files.
- Notes: None.

### Task 6: Final Verification and Implementation Review

- Status: COMPLETED
- Depends On: 5
- Objective: Validate the integrated change across all pre-flight checks, patch coverage, and get Astra 6.3's review of the finished implementation.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Delegate an implementation review to Astra 6.3 (`codex` / `gpt-6.3-astra`), address any valid findings, and re-run affected verification checks.
  3. Update plan statuses to `COMPLETED` and run `plan-status.py resume`.
- Validation: All pre-flight checks pass and Astra 6.3 implementation review is addressed cleanly.
- Notes: Local Windows `cargo-crap` is advisory; Linux CI is authoritative for CRAP and Unix-only tests. Patch coverage (`bun run coverage:diff`) must be >= 80%.

## Project Gates

- Plan review by Astra 6.3 (`gpt-6.3-astra`) before starting implementation (including re-review after addressing blocking findings).
- Implementation review by Astra 6.3 (`gpt-6.3-astra`) after implementation and verification complete.
- `security-stance` §6 auto-lock checklist verified (all three paths preserved; Win32/macOS code paths preserved).
- `POST_TASK_BEST_PRACTICES.md` checklist completed (scope, TODO archival, CHANGELOG, tests, formatting, summary template).

## Pre-flight Checks

Run before the plan may reach `COMPLETED`.

- [ ] `cmd.exe /c bun run type-check`
- [ ] `cmd.exe /c bun run lint`
- [ ] `cmd.exe /c bun run format:check`
- [ ] `cmd.exe /c bun run test:run`
- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `pwsh -File scripts/check-no-network.ps1` (or `powershell -File scripts/check-no-network.ps1`)
- [ ] `cmd.exe /c bun run pre-commit` (covers full test suites + coverage + patch coverage >= 80%)

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.

### DEC-001 — Windows private temp ACL and ReplaceFileW via existing windows-sys

- Date: 2026-12-18
- Task: 1
- Decision: Add `windows-sys 0.61` (already in workspace `Cargo.lock`) to `crates/mini-diarium-core/Cargo.toml` under `[target.'cfg(windows)'.dependencies]` to create private temp files with a current-user-only protected DACL (`CreateFileW`) and preserve existing destination DACLs on update (`ReplaceFileW`).
- Rationale: Astra 6.3 plan review Finding #1 showed `std::fs::rename` alone on Windows can discard a restrictive destination DACL and expose `auto_key` in a temp file with inherited permissions. Using `windows-sys` adds zero new crates to `Cargo.lock` and satisfies TODO-0182's "private temporary file" and "without weakening file permissions" requirements.

## Final Verification

Executed by Task 6: full frontend + backend test suites, type-check, ESLint, Prettier, Clippy, rustfmt, no-network check, patch-coverage check (`bun run pre-commit`), and Astra 6.3 implementation review.

## Approval Gate

Approved by user (explicit plan-and-implement request) and Astra 6.3 plan sign-off on 2026-12-18.

## Plan Self-Check

```
$ python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-18-atomic-config-writes-and-os-lock-flush-plan.md
W001 warning 0: Tracking says tracked but git does not track this file
0 error(s), 1 warning(s)
```

Note: W001 is expected until the new tracked plan file is staged/committed.

Run: 2026-12-18

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan> resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
