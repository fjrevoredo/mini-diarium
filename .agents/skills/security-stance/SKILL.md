---
name: security-stance
description: "Mini Diarium's opinionated security, encryption, and privacy stance. Load when touching crypto (crates/mini-diarium-crypto/src/crypto/), auth (crates/mini-diarium-core/src/auth/, commands/auth/), IPC boundaries (src/lib/errors.ts, src/lib/tauri/), auto-lock (screen_lock.rs, App.tsx idle timer), database schema/migrations (db/schema/), backups (backup/), config.json / JournalConfig, import/export, plugin sandbox (Rhai), search (in-memory scan, no plaintext index), debug dump, Tauri capabilities (src-tauri/capabilities/) or CSP (tauri.conf.json), E2E isolation env vars, or anything involving passwords, keys, nonces, zeroization, or entry persistence. Also load when reviewing or proposing new features to judge against the six PHILOSOPHY.md principles and five non-negotiables."
compatibility: Designed for Claude Code. Applies to Mini Diarium only.
---

# Mini Diarium — Security Stance

The opinionated, repo-specific security/privacy/encryption stance for Mini Diarium. Use this skill alongside (not instead of) `/security-review`. This document is **passive context** that loads whenever security-adjacent work appears; `/security-review` is a one-shot review command.

The authoritative sources are `PHILOSOPHY.md` and `SECURITY.md`. This skill distills the operational details: invariants, file:line anchors, footguns, and what-breaks-if-you-change-this. **When this document and an authoritative source disagree, the source wins** — file an update to this skill.

---

## 1. When to load this skill

Load when work touches any of:

- Crypto: `crates/mini-diarium-crypto/src/crypto/cipher.rs`, `crates/mini-diarium-crypto/src/crypto/password.rs`
- Auth: `crates/mini-diarium-core/src/auth/mod.rs` (composed slot ops + `AuthMethodInfo`), `crates/mini-diarium-crypto/src/auth/{password,keypair,auto_key}.rs` (the pure wrapping methods), `src-tauri/src/commands/auth/`
- IPC contract: `src/lib/tauri/`, `src/lib/errors.ts`, any new `#[tauri::command]`
- Auto-lock paths: `src/App.tsx` idle timer, `src-tauri/src/screen_lock.rs`, `src/lib/focus-lock.ts`, `src-tauri/src/window_focus.rs`, `src/lib/dialog.ts`
- DB schema / migrations: `crates/mini-diarium-core/src/db/schema/mod.rs` (`SCHEMA_VERSION`), `crates/mini-diarium-core/src/db/schema/compat.rs` (forward-compatibility guard), `crates/mini-diarium-core/src/db/schema/migrations/`
- Backups & rotation: `crates/mini-diarium-core/src/backup/`
- Journal config: `crates/mini-diarium-core/src/config.rs` (`JournalConfig`, `auto_key`, `require_all_auth`)
- Import / export: `src-tauri/src/commands/plugin.rs`, `commands/export.rs`, `import/*.rs`, `export/*.rs`
- Plugin sandbox: `crates/mini-diarium-core/src/plugin/rhai_loader/` (`runtime.rs` = engine + limits, `metadata.rs`, `validate.rs` = script checks, `install.rs` = install and remove, `mod.rs` = loader), `plugin/registry.rs`, `plugin/builtins.rs`
- Search (in-memory scan): `crates/mini-diarium-core/src/search/`, `src-tauri/src/commands/search.rs`, `src/state/search.ts`, `src/components/search/`
- Debug dump: `src-tauri/src/commands/debug.rs`
- File-read commands & allowlists: `src-tauri/src/commands/files.rs`
- Tauri capabilities: `src-tauri/capabilities/*.json`
- CSP: `src-tauri/tauri.conf.json` (`security.csp`, `dangerousDisableAssetCspModification`)
- Network isolation: `src-tauri/src/lib.rs` (init script, `on_navigation`, `on_new_window`), `src-tauri/src/webview_security/{windows,macos}.rs` (Windows COM handler, macOS WKContentRuleList handler); `src/lib/network-isolation-script.ts` (TS copy — must stay in sync with Rust)
- E2E env-var isolation: `src-tauri/src/lib.rs` (`MINI_DIARIUM_E2E*`)
- Sanitization of imported HTML/Markdown and of the print layer: `crates/mini-diarium-core/src/import/sanitize.rs` (ammonia), `src/lib/sanitize-html.ts` and `src/lib/markdown.ts` (DOMPurify)
- Anything involving passwords, keys, nonces, zeroization, or persistence of entry content

**Examples**
- Adding a new Tauri command that touches entries / files / auth / plugins → **load**
- Pure CSS-only change, i18n string addition, README typo → **do not load**
- Reviewing/proposing new features → **load** to apply the six principles + five non-negotiables

---

## 2. The five non-negotiables (absolute invariants)

From `PHILOSOPHY.md:165-169`. These are not preferences — they are red lines.

| # | Rule | Enforcement / Where it shows up first |
|---|------|---------------------------------------|
| 1 | **No network access.** Mini Diarium never initiates any network connection. OS-opener links (About screen, Onboarding) hand a URL to the system browser — the app makes no network call itself. | None of the three crate manifests — `src-tauri/Cargo.toml` (app crate), `crates/mini-diarium-core/Cargo.toml` (business layer), or `crates/mini-diarium-crypto/Cargo.toml` (crypto crate) — contains `reqwest`, `hyper`, `socket2`, `ureq`, etc. (`PHILOSOPHY.md:225`). Capabilities allowlist (`src-tauri/capabilities/default.json`) has no `http:*`. CI static check `scripts/check-no-network.ps1` (globs and scans all crate manifests) enforces this on every push. Adding a network crate or capability is the visible violation. |
| 2 | **No custom cryptography.** Standard algorithms and established libraries only. | Code review: any homegrown MAC, KDF, cipher mode, nonce scheme, or "encryption helper" is the violation. We use `aes-gcm`, `argon2`, `x25519-dalek`, `hkdf`, `zeroize`. |
| 3 | **No password recovery.** If credentials are lost, data is gone. Mitigation = register a second auth method, or keep the password in a password manager. An X25519 key file adds the risk in KI-29. | Peer-credential model (TODO-0165): every registered credential has the same authority. No path regains access without a registered credential, the master key is never stored in recoverable form, and no third party can reset anything. Every re-wrap of a slot needs fresh proof of a registered credential for the active journal: `change_password` (current password) or `replace_password_with_key_file` (a registered key file that unwraps to the session master key; refused while `require_all_auth` is on or unreadable). An unlocked session alone is enough only to add the first password (`register_password`). `remove_auth_method` refuses to delete the last slot. A path that resets a password with **no** registered credential is still the violation. |
| 4 | **No vendor lock-in.** Users must be able to export and migrate freely. | JSON + Markdown exports remain plaintext, with documented schema (`PHILOSOPHY.md:82-87`). Removing or proprietizing an export format is the violation. |
| 5 | **Honest threat documentation.** Document what IS protected and what IS NOT. Never overstate. | `SECURITY.md` table is the contract. Adding sync, sharing, or "encrypted by your account" without updating the threat model is the violation. |

**If an agent proposes a change that visibly conflicts with any non-negotiable: STOP. Surface the conflict to the user. Do not implement, even partially.**

---

## 3. Threat model at a glance

Compact form of `SECURITY.md`. This is the "what can I honestly promise?" cheat sheet.

| Threat | Protected? | By what mechanism | Where documented |
|---|---|---|---|
| Offline file access (stolen device, dumped backup, raw `diary.db`) | YES | AES-256-GCM per field, fresh random 12-byte nonce from `OsRng` per write | `SECURITY.md`, `crypto/cipher.rs:70-74` |
| Password guessing at rest | YES | Argon2id m=64 MiB, t=3, p=4 (exceeds OWASP 2023 minimums) | `SECURITY.md`, `crypto/password.rs:8-10` |
| Guessing a key file | YES | Random 256-bit private key | `SECURITY.md`, `auth/keypair.rs` |
| Break of X25519 (any copy made while a key file was registered) | NO | The copy holds both public keys, so it is enough for the attack. It also exposes the current journal until the master key is rotated. Password and local-only slots use no public-key cryptography. Do not add new uses of X25519 or other classical public-key algorithms; the replacement is TODO-0221 | `SECURITY.md`, `docs/KNOWN_ISSUES.md` KI-29 |
| Multi-credential compromise (revoke one, others unaffected) | YES | Each auth method wraps its own copy of the master key in `auth_slots` | `SECURITY.md` |
| Long-lived keys after lock | BEST EFFORT | Lock drops the DB connection and its key (a lock snapshot keeps it until the snapshot ends); `SecretBytes`/`Key` use `ZeroizeOnDrop`; `aes-gcm/zeroize` wipes cipher state. Transient stack copies can remain | `SECURITY.md`, `crates/mini-diarium-crypto/src/auth/mod.rs:21-53`, `crypto/cipher.rs:14-22`, `crypto/password.rs` |
| Running session on the device (unlocked) | NO | Out of scope — content lives in process memory; mitigated by locking | `SECURITY.md` |
| Swap or page file, hibernation file, crash dump | NO | The app does not lock memory. Recommend full-disk encryption that also covers swap | `SECURITY.md` |
| Malicious software on the device (keylogger, screen-cap, ptrace) | NO | Out of scope — protect the device first | `SECURITY.md` |
| Cloud-sync provider compromise of the DB file alone | PARTIAL | Sees only ciphertext. **If the same provider also holds the key file or `config.json` with `auto_key`, the journal is compromised.** | `SECURITY.md`, `docs/decisions/2026-04-passwordless-journal.md` |
| Coercion / credential theft from an unlocked device | NO | Out of scope — encryption cannot defend against an attacker who can observe or compel | `SECURITY.md` |

---

## 4. Crypto invariants (concrete numbers, not principles)

| Invariant | Value / shape | File:line | What breaks if changed |
|---|---|---|---|
| AES-GCM key size | 32 bytes (AES-256) | `crates/mini-diarium-crypto/src/crypto/cipher.rs:9` | Incompatible with all existing ciphertext |
| AES-GCM nonce size | 12 bytes | `crates/mini-diarium-crypto/src/crypto/cipher.rs:12` | AES-GCM spec violation; existing blobs unparseable |
| AES-GCM nonce generation | Random per encrypt via `OsRng.fill_bytes` | `crates/mini-diarium-crypto/src/crypto/cipher.rs:70-74` | Nonce reuse → catastrophic keystream-XOR leak |
| Ciphertext blob layout | `[nonce(12) ‖ ciphertext ‖ tag(16)]` | `crates/mini-diarium-crypto/src/crypto/cipher.rs:83-104` | All existing entries unrecoverable |
| Argon2id memory | 65536 KiB (64 MB) | `crates/mini-diarium-crypto/src/crypto/password.rs:8` | Weakening = faster offline crack; strengthening = slow unlock on older hardware. Either way: schema migration + CHANGELOG Security entry. |
| Argon2id iterations | 3 | `crates/mini-diarium-crypto/src/crypto/password.rs:9` | Same — migration class change |
| Argon2id parallelism | 4 | `crates/mini-diarium-crypto/src/crypto/password.rs:10` | Same — migration class change |
| X25519 HKDF info string | `b"mini-diarium-v1"` (constant) | `crates/mini-diarium-crypto/src/auth/keypair.rs:8` | All existing keypair slots unrecoverable |
| Wrapped-key blob (keypair) | `[eph_pub(32) ‖ nonce(12) ‖ ciphertext(32) ‖ tag(16)] = 92 bytes` for a 32-byte master key | `crates/mini-diarium-crypto/src/auth/keypair.rs:12-14` | Existing keypair slots unparseable |
| `SecretBytes` | `#[derive(ZeroizeOnDrop)]`; Debug shows `SecretBytes([REDACTED; N])` | `crates/mini-diarium-crypto/src/auth/mod.rs:21-53` | Keys linger in heap; `Debug` would leak bytes |
| `Key` struct | `#[derive(Zeroize, ZeroizeOnDrop)]`; Debug shows `[REDACTED]` | `crates/mini-diarium-crypto/src/crypto/cipher.rs:14-22` | Same leak class |
| Master-key generation | 32 random bytes from `rand_core::OsRng.fill_bytes` into a `Zeroizing` buffer that is wiped before `generate_master_key` returns | `crates/mini-diarium-core/src/db/schema/master_key.rs` | Predictable / reused master key would be catastrophic |
| Password-slot format | v2: `MDP2` header (format, KDF id, Argon2 version, m/t/p, salt) + `nonce ‖ ct ‖ tag`; header is AES-GCM AAD; wrapping key = Argon2id raw output → HKDF-SHA256 (`mini-diarium:password-slot:v2`); bounds checked before the KDF | `crates/mini-diarium-crypto/src/auth/password.rs`, `crypto/password.rs` | Writing any other layout, or storing a password hash in the slot, is a regression. The original layout stays read-only and is upgraded on the next password unlock (`auth/upgrade.rs`) |
| Master-key generation counter | `db_settings.master_key_generation` (absent = 0), incremented by every rotation | `crates/mini-diarium-core/src/auth/rotate.rs`, `backup/restore.rs` | Whole-journal restore refuses a snapshot with a lower generation or an original-layout password slot |
| Schema version | `pub const SCHEMA_VERSION: i32` (current value in source) | `crates/mini-diarium-core/src/db/schema/mod.rs` | Bump on every schema change; each bump must decide `min_reader_version` (`db/schema/compat.rs`) |
| Import and export limits | 256 MiB for one entry, 32,768 px and 120 million px for one picture, 100 MB for a script that holds everything, 200 MiB free disk space. All values: `docs/decisions/2026-12-imports-exports-any-size.md` | `crates/mini-diarium-core/src/import/`, `disk.rs`, `db/queries/images/storage.rs` | A limit applies to one entry or value, never to the file. Too high → memory DoS; too low → legitimate imports fail |
| Max text file read | 1 MiB (`MAX_TEXT_FILE_BYTES`) | `src-tauri/src/commands/files.rs` | Same DoS class |
| Max key file read | 1 KiB (`MAX_KEY_FILE_BYTES`), zeroizing buffer, one shared reader `read_private_key_from_file` | `src-tauri/src/commands/auth/auth_core.rs` | Same DoS class; a second reader would drift from the unlock format |
| Backup retention policy | tiered: 10 recent + 1/day × 14 d + 1/week × 8 w + 1/month × 12 mo; storage budget `max(2 GiB, 3 × journal size)` | `crates/mini-diarium-core/src/backup/policy.rs:25-37` | Disk-use guarantee, not a crypto invariant; changing it is a user-facing policy change |

**Rule for any change to a row in this table:**

1. Schema migration with `SCHEMA_VERSION` bump in `db/schema/mod.rs`.
2. Explicit `### Security` section in the next CHANGELOG entry, plus user-facing notes.
3. `SECURITY.md` update if the threat model shifts.
4. Stop and confirm with the user before silently "upgrading" parameters.

---

## 5. Auth architecture

A random **256-bit master key** is generated at journal creation (`db/schema/master_key.rs`). It encrypts every entry field with AES-256-GCM. The master key itself is **never** stored in plaintext — it is wrapped per registered auth slot in the `auth_slots` table (schema v3+). See `SECURITY.md`.

Three wrap methods exist:

| Method | File | Wrap mechanism | Stores |
|---|---|---|---|
| `PasswordMethod` | `crates/mini-diarium-crypto/src/auth/password.rs` | Argon2id + HKDF-SHA256 derived key + AES-256-GCM (header as AAD) | v2 header with KDF parameters and salt + AES-GCM blob; no password hash |
| `KeypairMethod` | `crates/mini-diarium-crypto/src/auth/keypair.rs` | X25519 ECIES + HKDF-SHA256 + AES-256-GCM | X25519 public key + 92-byte ECIES blob |
| `AutoKeyMethod` | `crates/mini-diarium-crypto/src/auth/auto_key.rs` | 32-byte device-bound random key + AES-256-GCM (no KDF — already 32 bytes of entropy) | Wrapping key hex lives in `config.json`, **not** in the DB |

Hard rules:

- **`change_password` is O(1)**: re-wraps the master key only. **Never re-encrypt entries on password change** — that conversation always ends in a production bug. See `SECURITY.md`.
- **Master-key rotation is the one path that re-encrypts entries.** `rotate_master_key` (core `auth/rotate.rs`, command `commands/auth/auth_rotate.rs`) needs fresh proof (password if the journal has one, else a registered key file, else the device key), takes a safety snapshot, and does everything in one write transaction: re-encrypt every encrypted column, recompute fingerprints and the `db_settings` MAC, re-wrap every slot with compare-and-swap, bump `master_key_generation`. The session key switches only after commit. A new encrypted column must be added to the rotation inventory, to `backup/store.rs` `verify_key_decrypts`, and to the rotation tests, or rotation leaves it under the old key.
- **`replace_password_with_key_file` (TODO-0165)** re-wraps the session master key under a new password in the existing password slot after fresh proof of a registered key file. Core (`crates/mini-diarium-core/src/auth/replace_password.rs`) owns the rule: the key must unwrap a registered keypair slot to the exact session master key (`subtle::ConstantTimeEq`), and the policy fails closed (`require_all_auth` absent or `"false"`, no MAC row, legacy `config.json` flag false and readable). The app command (`src-tauri/src/commands/auth/auth_replace.rs`) owns the `.key`/`.txt` allowlist, the `with_same_session` binding, the legacy-flag read (matched on the session's database path, inside the guarded section, in both the command and the eligibility query), the `run_blocking` worker for the key-file read and wrap, and the fixed log line. `can_replace_password_with_key_file` is the read-only eligibility query the UI must use.
- **Known asymmetry (TODO-0166):** `register_keypair` and `remove_auth_method` still require the current password. Since a key-file holder can replace the password first, those gates are friction, not a security boundary. Do not describe them as protection against a key-file holder; TODO-0166 makes them accept fresh proof of any registered credential.
- **`remove_auth_method` refuses to delete the last slot.** That guard lives in `remove_auth_method_inner` (`src-tauri/src/commands/auth/auth_slots.rs`). Never remove or weaken it. Removing the only auth method = unrecoverable journal.
- **`require_all_auth` (per journal)** forces `unlock_diary_all_methods`. Single-method unlock paths must keep the guard. The guard is the `verify_require_all_auth` call in each single-method branch of `commands/auth/auth_core.rs`. When adding a new single-method unlock path, add the guard there too. The flag has an HKDF-SHA256 MAC row, but the MAC is written and not yet verified, so it does not protect the policy against someone who can modify the journal file.
- **Passwordless (`AutoKeyMethod`)** is accepted per `docs/decisions/2026-04-passwordless-journal.md`. Trade-off: OS-account compromise = journal compromise. The UI surfaces this via an explicit acknowledgement checkbox in `PasswordCreation.tsx`. The `auto_key` hex **must** stay in `config.json` — moving it into the DB creates a decryption circularity (you would need the key to decrypt the key).
- **Master-key returns** travel as `SecretBytes` (`crates/mini-diarium-crypto/src/auth/mod.rs:21-53`) so they zeroize on drop even if the caller forgets.
- **Both success and error paths zeroize.** Wrong-password code paths must also call `.zeroize()` on derived wrapping keys. `crypto/password.rs` does this with `Zeroizing` buffers.

---

## 6. Auto-lock: all three paths must fire

Auto-lock is a triple-path mechanism. **A change to one path is implicitly a change to all three** — the agent must verify the other two still work.

### Path A — Frontend idle timer (`src/App.tsx`)

- Tracks user activity events: `mousemove`, `keydown`, `click`, `touchstart`, `scroll` (`App.tsx`).
- After `autoLockTimeout` seconds of inactivity, calls `lockJournal()` (`App.tsx`).
- Cleanup in `onCleanup` removes listeners and clears the timer (`App.tsx`).
- Controlled by `autoLockEnabled` + `autoLockTimeout` preferences.

### Path B — Backend OS events (`src-tauri/src/screen_lock.rs`)

- Windows: `WM_WTSSESSION_CHANGE` (lock/logoff) + `WM_POWERBROADCAST` (suspend) via Win32 subclass (`screen_lock.rs:1-125`).
- macOS: screen-sleep + system-sleep + `com.apple.screenIsLocked` notifications.
- Both signal a pre-started `OsAutoLockWorker` (`commands/auth/mod.rs`) non-blockingly with a 1-second absolute deadline (`OS_LOCK_FLUSH_TIMEOUT`). The worker emits `'journal-locking'` (with request ID and session ID), waits up to the remaining deadline for `'journal-locking-ack-{id}'` while the frontend freezes input (`src/lib/input-freeze.ts`) and flushes pending edits, and then locks the observed session unconditionally (fail-closed on timeout, negative ack, emit failure, or panic) and emits `'journal-locked'` (or `'journal-locking-cancelled'` if the session already changed).
- **Fires even when the app is in the background.**

### Path C — Frontend focus-loss lock (`src/lib/focus-lock.ts` + `src-tauri/src/window_focus.rs`, wired in `App.tsx`)

- **Not** DOM `visibilitychange` — the original design, disproven by manual testing (TODO-0068): WebView2 does not reliably update `document.visibilityState` on window minimize (confirmed with the CDP debugger fully detached, ruling out an automation-tooling confound).
- Detection lives in Rust (`window_focus.rs`): `on_window_event` on `WindowEvent::Focused`, emitting `"window-unfocused"` (false) / `"window-focused"` (true). A single push-based event pair covers minimize, Alt+Tab/Cmd+Tab away, clicking another app's window, and (on macOS) Cmd+H "Hide" — all of these resign/regain the window's key/active status at the OS level: `WM_KILLFOCUS`/`WM_NCACTIVATE` (Windows), `windowDidResignKey` (macOS — its own doc comment in tao explicitly calls out the Cmd+Tab case), GTK `focus-out-event` (Linux, forwarded as a genuine `WindowEvent` unlike minimize/iconify, which GTK only tracks internally). No polling needed — this superseded an earlier `is_minimized()`-polling design once source inspection confirmed `Focused` is reliably forwarded on all three platforms.
- **Debounced, not immediate** (`FOCUS_LOSS_DEBOUNCE_MS`, `focus-lock.ts`, default 3000ms, parametrized as an `options.debounceMs` field so it's overridable in tests and easy to retune): user feedback after shipping the immediate-lock version reported that a misclick outside the window locked the journal instantly, which was too aggressive. `window-unfocused` now starts a `setTimeout` instead of locking; `window-focused` clears it. `isDialogOpen()` and `isUnlocked()` are (re-)checked when the timer actually fires, not at the initial event, since either can change during the debounce window.
- **Design iteration history**: (1) frontend-only `visibilitychange`/`blur` — disproven, WebView2 doesn't fire it reliably on minimize; (2) Rust `is_minimized()` polling + a macOS-specific `NSApplication.isHidden` poll for Cmd+H — replaced because it missed alt-tab/click-away entirely, which the user confirmed was undesired (intent is "lock on any focus loss"); (3) `WindowEvent::Focused(false)`-only, immediate lock — replaced after the user reported it was too aggressive (locks on a misclick); (4) current: `Focused(false)`/`Focused(true)` pair + debounce.
- Native dialogs (export/import/key-file save) also resign the main window's focus the same way real focus-loss does. `src/lib/dialog.ts` wraps `open`/`save`/`confirm` from `@tauri-apps/plugin-dialog` with a shared open-dialog counter (`isDialogOpen()`); `focus-lock.ts` checks it when the debounce fires. **Every dialog call site must import from `dialog.ts`, never the plugin directly** — src/AGENTS.md gotcha #12 — or it reopens the false-positive gap. A dialog that closes within the debounce window also self-cancels via the `window-focused` event when focus returns to the main window.
- **Reschedule, not abandon, when the debounce fires while `isDialogOpen()` is true** (Task 3.5 of `docs/archive/project-support-overlay-plan.md`, 2026-08-21): the debounce check used to `return` outright when `isDialogOpen()` was true at fire time, which meant a dialog left open longer than the debounce window disabled the lock for the rest of that open period, however long. It now reschedules itself (`scheduleCheck`) and re-checks every `debounceMs` until `isDialogOpen()` returns `false`, at which point it locks if the window is still unfocused and the journal is still unlocked — the lock is delayed, not skipped. `dialog.ts`'s `openUrlSuppressingFocusLoss()` (added by the same task, used by the app's own external links; editor links still call `openUrl` directly) is a second, **time-bounded** producer of `isDialogOpen() === true`: it increments the same counter for a fixed `EXTERNAL_HANDOFF_SUPPRESS_MS` (3500ms, kept in `dialog.ts` and hand-synced to stay strictly greater than `FOCUS_LOSS_DEBOUNCE_MS` to avoid a circular import) rather than for a dialog's actual open/close lifetime, since `openUrl()` resolves immediately and there is no promise to await for the browser handoff itself.
- **Known gap**: the dialog guard only covers the app's own dialogs. It does not cover the native menu bar, OS notifications, or other focus-stealers outside the app's own dialog call sites. Closing that fully would need a "does the newly-focused window belong to our own process" check, which is unreliable on Linux/Wayland — the same class of problem that broke the `visibilitychange` design. Not attempted; flagged as a known limitation instead.
- Frontend (`focus-lock.ts`) listens for `"window-unfocused"`/`"window-focused"` via `@tauri-apps/api/event`'s `listen()` and calls `lockJournal()` when the debounce timer fires, `autoLockOnFocusLoss` is enabled (`preferences.ts`, default `false`), the journal is still unlocked, and `isDialogOpen()` is false.
- Guarded multiple ways: the wiring `createEffect` only registers both listeners while `enabled() && isUnlocked()` (cleaning up both unlisten fns and any pending debounce timer — including handling the case where disposal races the pending `listen()` promise — when either goes false); `window-focused` cancels a pending debounce as the primary "don't lock" path; `isDialogOpen()`/`isUnlocked()` are re-checked at fire time as defense-in-depth.
- The Rust handler runs for the app's lifetime regardless of the preference — it only emits events; the frontend decides whether to act on them. Keeps Rust free of preference/lock-state/timing awareness, consistent with `preferences.ts` being frontend/localStorage-only.

### Frontend listener (`src/state/auth.ts`)

- `setupAuthEventListeners()` listens for `'journal-locking'` (pre-lock cleanup) and `'journal-locked'` (post-lock state reset).
- Wired in `App.tsx` on mount.

**Checklist for any change here:**
- [ ] If you touched `App.tsx`, did backend OS lock (Path B) and the focus-loss lock (Path C) still result in a clean UI lock?
- [ ] If you touched `screen_lock.rs`, did the idle-timer path (Path A) and the focus-loss lock (Path C) still call `lockJournal` cleanly?
- [ ] If you touched `focus-lock.ts`, did the idle-timer path (Path A) and backend OS lock (Path B) still fire independently?
- [ ] Did the `'journal-locked'` event still propagate?
- [ ] Were the platform-specific Win32 / macOS code paths preserved?
- [ ] If you added a new native dialog call site, does it import `open`/`save`/`confirm` from `src/lib/dialog.ts` (not `@tauri-apps/plugin-dialog` directly)? A direct import reopens the false-positive-lock gap Path C's dialog guard exists to close.

---

## 7. The IPC / error sanitization boundary

- **Every** Tauri `invoke()` failure that reaches user-visible UI must go through `mapTauriError(err, t)` from `src/lib/errors.ts`.
- What it strips: filesystem paths, OS error codes (`os error N`), `rusqlite`/`sqlite`/`argon2` internals.
- What it passes through verbatim: already-user-friendly strings (`"file is too large"`, wrong-password messages — see the regex matches at `errors.ts`).
- Call sites that may **omit** the translator argument `t`: module-level state (e.g., `src/state/auth.ts`) where no i18n context is available — `mapTauriError` falls back to `defaultT` (English) per the JSDoc at `errors.ts`. Those errors go to an `error` signal, **not** raw display.

**Red flag patterns to grep for during review:**

```
catch { setError(err.toString()) }
catch { setError(err.message) }
catch (err) { setError(String(err)) }
```

Any of these without `mapTauriError` is a bug. Fix at the call site.

**Useful grep:**
```
invoke\(|from '@tauri-apps/api'
```
For each match, confirm the surrounding `catch` block routes through `mapTauriError`. See `src/AGENTS.md` "Error Handling" for the canonical pattern.

---

## 8. Data-at-rest rules

| Surface | Encrypted? | Allowed contents | Forbidden contents |
|---|---|---|---|
| `diary.db` | YES — per-field AES-256-GCM | Encrypted entry title/body, `auth_slots` (wrapped master key copies), `db_settings` (schema v6: `require_all_auth` + HKDF-SHA256 MAC row, written and not yet verified), schema metadata | Plaintext entry content; FTS index (removed in schema v4); plaintext title/body |
| `config.json` | NO — plaintext by design | Journal metadata (id, name, path), the selected backup folder `user_backups_dir` (returned over IPC only for the unlocked journal), optional `auto_key` hex (32-byte random wrapping key), `active_journal_id` | Entry content; passwords; master key (plaintext); Argon2 PHC hashes; X25519 private keys; relative paths in journal entries (silently rejected — path-traversal guard); `require_all_auth` flag (moved to `diary.db` `db_settings` table in schema v6) |
| `backups/` and app data `safety/<key>/` | YES — encrypted SQLite snapshots | Separate policies in core `backup/policy.rs`. Safety copies always run. | Plaintext content, keys or credentials |
| Selected backup folder `<folder>/fenmark-<journal id>/` | YES — encrypted SQLite snapshots; the `manifest.json` beside them is plaintext | Snapshots plus a reduced manifest: dates, triggers, sizes, SHA-256 checksums, random journal ID (`docs/decisions/2026-12-user-backup-folder.md`) | Paths, journal names, entry counts, date ranges, credential types, keys. SQLite never opens a file here |
| App data `user-backups/<journal id>/` | YES for snapshots; `catalog.json` is plaintext | Outbox of verified snapshots that wait for the folder, and the local catalog | The path of the selected folder; journal names; entry content |
| App data `backup-failures/<journal key>/<SHA-256 of the folder path>.json` | NO: plaintext | Time and trigger of the last failed user backup | Paths, error texts, journal names |
| Key files | N/A — owned by user | The X25519 private key (hex). Mode `0o600` on Unix; NTFS ACLs on Windows. App **never** keeps a copy. | App-side caching of the file or its contents. There is no "reveal key" UI — do not add one. |
| Exports (JSON / Markdown) | NO — **intentionally plaintext** | The portability contract from Principle 4 (`PHILOSOPHY.md:67-88`). UI must warn before write. | Encrypted-export formats. Don't add one without an explicit design review — conflicts with Easy In, Easy Out. |
| `localStorage` | NO | `'preferences'` (`autoLockEnabled`, `autoLockTimeout`, `hideTitles`, `enableSpellcheck`, etc.); `'theme-preference'` (`auto`/`light`/`dark`); `'theme-overrides'` (CSS token JSON). See `src/AGENTS.md` Gotcha #7 for the three-key fan-out. | Entry content; passwords; master key; auth material; decrypted anything |
| Debug dump (`commands/debug.rs`) | NO — written to user-chosen path | Entry counts, distinct-day count, word totals, date range, plugin counts, schema version, OS info, build type, preferences JSON passed from frontend (`debug.rs`) | Entry titles or bodies; passwords; keys; auth material; filesystem paths beyond the diary directory root |

**Reconciliation: `auto_key` in `config.json` vs. "no plaintext on disk"**

The non-negotiable on plaintext storage (root `AGENTS.md`, Security Rules) is about *diary content*, not wrapping keys. `auto_key` is a 32-byte random AES wrapping key; the entries it wraps remain AES-256-GCM ciphertext on disk. The ADR (`docs/decisions/2026-04-passwordless-journal.md`, "What this is *not*") makes this explicit. **Do not "fix" this by moving plaintext entries somewhere else, or by removing `auto_key`.** The trade-off is documented and acknowledged in the UI.

**WAL-mode caveat:** SQLite is in default journal mode (DELETE), not WAL. Snapshots are never a file copy: `backup/store.rs` writes them with `VACUUM INTO` a `.tmp` file, then fsync, atomic rename and a read-only decrypt check. Keep that sequence. A change to WAL needs a review of the backup code first.

---

## 9. Search: in-memory scan (no plaintext on disk)

FTS was removed in v0.2.0 (schema v4) because the plaintext `entries_fts` table defeated encryption at rest. Search was reintroduced as an in-memory scan: each query decrypts entries (same decrypt path as export/stats), matches case- and accent-folded terms, builds HTML-escaped `<mark>` snippets, and discards everything. Nothing searchable is written to disk. **Do not delete any of these:**

| Layer | Path | Purpose |
|---|---|---|
| Rust command | `src-tauri/src/commands/search.rs` | `SearchResult` struct + `search_entries` (in-memory decrypt + scan) |
| TS wrapper | `src/lib/tauri/search.ts` | `SearchResult` interface + `searchEntries(query)` |
| State | `src/state/search.ts` | `searchQuery`, `searchResults`, `isSearching` signals |
| UI | `src/components/search/SearchOverlay.tsx` (+ `SearchBar.tsx`, `SearchResults.tsx`) | Palette-style dialog mounted in `MainLayout` |
| Reindex anchors | `// Search index hook:` comments in `crates/mini-diarium-core/src/db/queries/entries/{insert,update,delete}.rs` and `src-tauri/src/commands/plugin.rs` (bulk) | Unused today (in-memory scan needs no index); mark where a future encrypted index would plug in |

**Constraints for any future implementation (non-negotiable):**

1. **No plaintext on disk.** Encrypted index, or in-memory rebuilt at unlock, or SQLCipher-style encrypted FTS. Do not reintroduce a plaintext FTS5 table.
2. **Schema migration required.** Bump `SCHEMA_VERSION` in `db/schema/mod.rs`, add a migration step, and decide `min_reader_version` (`db/schema/compat.rs`).
3. **All reindex hooks wired.** Every `// Search index hook:` site must call into the new module.
4. **The UI exists.** Keep `SearchOverlay.tsx` as the entry point. See `src-tauri/AGENTS.md` "Search" for the design constraints.

---

## 10. Plugin / Rhai sandbox

- User scripts live in `{app_data_dir}/plugins/*.rhai`. No filesystem access and no network access. The defaults of `Engine::new()` are **not** a sandbox; `create_sandboxed_engine` (`plugin/rhai_loader/runtime.rs`) and the crate features close it:
  - `import`: removed by the `no_module` feature of `rhai` in `crates/mini-diarium-core/Cargo.toml`. Without it a script can read files by a computed path, network shares included. Never drop this feature.
  - `eval`: disabled symbol, so the script does not compile. `sleep`: overridden to return an error, because it blocks the thread, so a cancel could not stop it. `print`/`debug`: silent, because journal text must not reach the standard output.
  - There is no operation limit. Cancel, a lock, the end of the journal side and the disk reserve stop a script. Limits: 32 call levels, 100 MB of text and 1,000,000 array items or map fields per value (nested values included, `parse_json` results too), 1 MiB per script file (`MAX_SCRIPT_BYTES` in `mod.rs`).
  - `on_progress` asks before each step if the run must stop, also inside callbacks of `map`, `filter` or `sort`. It is the only thing that ends an endless loop, so never remove it, and never reuse an engine for a second run.
  - Errors of host functions use `ErrorTerminated`, which `try` cannot catch, and the first one stays the result of the run. Rhai's `sort` ignores errors of its callback, so a script could otherwise skip a refused entry. Register arguments as `Dynamic` and check the type yourself: a wrong type is an error that `try` can catch.
  - Rhai checks sizes after a call returns. `replace` and `parse_json` check first, because one call could end the process. Total memory has no limit: a callback that returns a large array for each item can still use it up. A plugin can therefore crash the app, but it cannot read files or send data.
  - After each `rhai` upgrade, look for new default packages, keywords or features that reach files, time or output.
- Built-ins and Rhai plugins share the same `ImportPlugin`/`ExportPlugin` traits (`plugin/mod.rs`). There is **no privileged built-in path** — built-ins implement the same interface as user-provided extensions (see `PHILOSOPHY.md:204`).
- Plugins run outside the registry lock, so two threads can run one script at the same time. The `sync` feature of `rhai` makes `AST` `Send + Sync` for this. **Never drop the feature and never add an `unsafe impl Send`/`Sync` in its place**: without it the AST counts references without atomics. The Engine is created for each run; do not cache one. See `src-tauri/AGENTS.md` Gotcha #8.
- Rhai's `export` is a reserved keyword → export scripts must define `fn format_entries` (not `fn export`). The `RhaiExportPlugin` wrapper calls `"format_entries"` internally. See `src-tauri/AGENTS.md` Gotcha #7.
- **Reload threat model.** The registry is built at startup and again after an explicit user action: install, remove or reload (`PluginStore` in `commands/plugin.rs`). A new registry is built completely and then replaces the old one; a run in progress keeps its version. Plugins have no access to the unlock path, the keys or the database, so a reload cannot change a running unlock. Rules that keep this true:
  - Never watch the plugins folder and never reload without a user action. Another process that writes to the folder must not get code into a running app.
  - Installation goes through `inspect_script`, then `install_script` with the fingerprint, so only the text that the user saw is installed. Never add an installation from a URL.
  - `migrate_journal_plugins` runs once. Never copy scripts from a journal folder at each start: a shared or synced folder could then add a plugin.
- **The message of a script never goes into a log**, backend or UI, because both go into the debug dump and a script can put journal text into the message. Log the plugin ID and `PluginError::code()`. The message can go to the screen.

---

## 11. Import / export safety

- **Imports always create new entries.** There is **no date-conflict merge** (`PHILOSOPHY.md:73`). Re-import = duplicates; that is the correct behaviour.
- **File-size caps:**
  - Imports: no limit for the file. The parser holds one entry, and limits for one entry, text and picture apply while it reads. Never collect a file or a journal in memory.
  - Markdown single-file read: 1 MiB (`MAX_TEXT_FILE_BYTES` at `src-tauri/src/commands/files.rs`).
- **File-read allowlists** (no wildcards):
  - `read_file_bytes` accepts only `jpg`, `jpeg`, `png`, `gif`, `webp`, `bmp` (`commands/files.rs`).
  - `read_text_file` accepts only `.md` (`commands/files.rs`).
  - **Any new file-read command must add an explicit extension allowlist and a size cap.** No exceptions.
- **HTML sanitization uses one allowlist in two places.** Every file import, built-in or Rhai, goes through `EntrySink::add` (core, `import/sanitize.rs`) before the insert. Markdown import and the print layer go through `sanitizeEntryHtml` (`src/lib/sanitize-html.ts`); the print layer needs it because it has no editor schema and older entries were stored without a cleanup. **Do not bypass either**, and change both lists together when the editor gets a new element, attribute or style. Images must be embedded `data:` URIs of the types in the image store.
- **Dates:** `EntrySink::add` refuses the whole import when one date is not a real `YYYY-MM-DD` date. The message names the position of the entry and never the value, because it reaches the plaintext log. Importers must pass a bad date through, not skip the entry silently.
- **Jobs:** an import or export runs through `Jobs` (`commands/jobs.rs`). Every path that locks, switches, replaces, moves or closes the journal calls `Jobs::close` before it waits for `backup_ops` or `db`. Otherwise a long import delays the lock.
- **Export files:** only `export::run_export` writes them. It uses a private temporary file next to the target, and every target and temporary path passes `ensure_safe_destination` (`commands/destination.rs`). After a crash the temporary file can stay, with readable text. The user documentation says so.
- **Export side:** JSON and Markdown are intentionally plaintext (Principle 4). Adding an "encrypted export" format requires explicit design review — it conflicts with Easy In, Easy Out (Principle 4 in `PHILOSOPHY.md:67-88`).
- The reindex hook in `src-tauri/src/commands/plugin.rs` (`// Search index hook:`) must be preserved when refactoring imports — see Section 9.

---

## 12. Runtime boundaries (Tauri capabilities, CSP, E2E isolation)

### CSP (`src-tauri/tauri.conf.json`)

Current CSP:
```
default-src 'self' data:; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost; worker-src 'none'; child-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'; manifest-src 'none'
```

**Any broadening — external `script-src`, wildcard origins, `'unsafe-eval'`, remote `connect-src` — is a breaking security change.** Requires non-negotiable review and a `### Security` CHANGELOG entry.

### `dangerousDisableAssetCspModification: ["style-src"]` (`tauri.conf.json`)

**This flag is intentional. Do not remove because the name looks scary.**

Reason: Tauri injects a runtime nonce into every CSP directive. When a nonce is present in `style-src`, browsers ignore `'unsafe-inline'` per the CSP spec. This silently breaks TipTap's inline `style="text-align: X"` node-attribute rendering — alignment looks broken in production builds with no console error in dev. The flag disables nonce injection **only** for `style-src`; `script-src` remains nonce-protected.

See `src/AGENTS.md` Gotcha #8 (issue #63). Do not remove or restructure without testing alignment in a **production build** (dev mode masks the bug).

### Tauri capabilities (`src-tauri/capabilities/default.json`)

Current allowlist:
```
core:default
core:window:allow-close
opener:default
dialog:default
window-state:default
```

**No network, no unrestricted fs, no shell, no updater.** Adding any of:
- `http:*`
- `fs:allow-*` without a tight scope
- `shell:*`
- `updater:*`

…is a security decision. Justify in the PR description and add to `SECURITY.md` Operational Security.

### E2E isolation env vars

`MINI_DIARIUM_E2E`, `MINI_DIARIUM_APP_DIR`, `MINI_DIARIUM_DATA_DIR` are read **only** in `src-tauri/src/lib.rs` at setup time. Verified by `grep -rn 'MINI_DIARIUM_E2E\|MINI_DIARIUM_APP_DIR\|MINI_DIARIUM_DATA_DIR' src-tauri/src/` (outside `lib.rs`, only a doc comment in `auth_journals.rs` matches).

**Never read these env vars in commands or business logic.** Doing so leaks test-only escape hatches into production builds (anyone setting the env var bypasses the protection). Any new reference outside `lib.rs` is a bug — move it back to `lib.rs` setup and pass the result through `State<>` if needed.

---

## 13. Concurrency & state-handling rules

- `DiaryState` = `Mutex<Option<DatabaseConnection>>`. `None` = locked, `Some(db)` = unlocked. See `src-tauri/AGENTS.md` "Security Rules".
- Every entry-accessing command must check unlocked state. Use `with_unlocked_db`; it does this:
  ```rust
  let db = db_state.as_ref().ok_or("Journal must be unlocked")?;
  ```
  (This exact string — or one matched by `errors.ts` `journal (must be|is not) unlocked` — so `mapTauriError` can route it to `errors.journalNotUnlocked`.)
- **Mutex poisoning must not panic.** Commands must propagate a string error rather than letting a panic escape the Tauri boundary. A panic in a synchronous command can abort the process, because it unwinds into the WebView callback. A panic on a background thread (an `async` command, `run_blocking`) does not abort: it poisons every mutex the panicking thread held, and later `.unwrap()` calls on those mutexes panic too. A panic inside `commands::run_blocking` auto-locks the journal (reason `background-task-failed`), and every lock path recovers poisoned guards so the connection is always dropped (TODO-0147). For DB-only commands, use `with_unlocked_db` (canonical errors: `"Journal state lock failed"` / `"Journal must be unlocked"`). For commands that must open-code the preamble, use `.map_err(|_| "Journal state lock failed".to_string())`. **Do not** use `.unwrap()` on a Mutex — that converts a poisoned lock into a process abort.
- **Schema migrations** (`db/schema/migrations/`) must be idempotent and wrapped in a transaction. Historical v3→v4 and v4→v5 followed this; new migrations must too. Bump `SCHEMA_VERSION` (`db/schema/mod.rs`) and document the migration step inline. Every bump must also decide the forward-compatibility marker `db_settings.min_reader_version` (set it in both the migration step and `create_schema`, or delete it) and update the tripwire in `db/schema/compat.rs` — see the checklist there and `docs/decisions/2026-09-schema-forward-compatibility.md`. Any new open path must call the compat guard before its first write.
- New commands must be registered in **two** places: `src-tauri/src/commands/mod.rs` (module) and `lib.rs` `generate_handler![]`. Missing either causes silent failure or compile error. Add the typed wrapper in the matching command-category sub-file under `src/lib/tauri/`. See `src-tauri/AGENTS.md` "Adding a New Tauri Command".
- `unsafe` blocks outside crypto crates appear in: `screen_lock.rs` (Win32 subclass / WTS APIs), the network-isolation handlers in `webview_security/{windows,macos}.rs`, `spellcheck.rs`, `lib.rs` (startup), and core `config/win_atomic.rs`. Each `unsafe` block has a `// SAFETY:` comment justifying it. **Any new `unsafe` block elsewhere requires explicit security review and a `SAFETY:` block matching that pattern.**

---

## Useful greps (canary searches for review)

Run these before merging anything that touched a Section 1 surface. A surprising result is usually a bug.

| Goal | Command |
|---|---|
| Network crates snuck into Cargo.toml | `grep -nE 'reqwest\|hyper\|socket2\|ureq' src-tauri/Cargo.toml crates/*/Cargo.toml` |
| Raw error display without sanitization (frontend) | `grep -rnE "setError\((err\.toString\(\)\|err\.message\|String\(err\))" src/` |
| `invoke()` call sites that may need `mapTauriError` review | `grep -rn "invoke(" src/lib/tauri/` and audit downstream callers |
| `MINI_DIARIUM_E2E*` env vars leaking outside `lib.rs` | `grep -rn "MINI_DIARIUM_E2E\|MINI_DIARIUM_APP_DIR\|MINI_DIARIUM_DATA_DIR" src-tauri/src/` (code matches in `lib.rs` only; one doc comment in `auth_journals.rs`) |
| `unwrap()` on the diary mutex (Mutex-poison panic risk) | `grep -rn "state.db.lock().unwrap" src-tauri/src/` (matches in test modules are expected) |
| New `unsafe impl` blocks | `git grep -n "unsafe impl" -- src-tauri/src crates` (expect: zero — the platform handlers in `webview_security/` use `unsafe {}` blocks, not `unsafe impl`) |
| New file-read commands without allowlist | `grep -rn "std::fs::read" src-tauri/src/commands/` and confirm extension/size guards |
| Plaintext logging of secret material | `grep -rnE "info!\|debug!\|println!\|eprintln!" crates/mini-diarium-core/src/auth/ crates/mini-diarium-crypto/src/auth/ crates/mini-diarium-crypto/src/crypto/` and confirm no secrets in format args |
| FTS reintroduction | `grep -rn "fts5\|entries_fts" src-tauri/src/ crates/` (only `db/schema/legacy.rs` and `db/schema/migrations/`) |

---

## A. Change-review checklist (use before proposing a diff)

Run through this list when modifying anything in Section 1's load-trigger surfaces.

- [ ] Does this introduce a network dependency (crate, capability, fetch)? **STOP if yes.** Violates non-negotiable #1.
- [ ] Does this introduce custom crypto (homegrown MAC, KDF, nonce scheme, cipher mode)? **STOP if yes.** Violates non-negotiable #2.
- [ ] Does this add a code path where passwords / master key / `SecretBytes` are logged, printed, serialized into telemetry, or copied into an unzeroized buffer? **Fix before merging.**
- [ ] Does this add a new `invoke()` call? Is its error piped through `mapTauriError(err, t)`?
- [ ] Does this change crypto parameters (Argon2id m/t/p, AES key size, nonce length, HKDF info)? **Schema migration + CHANGELOG `### Security` + `SECURITY.md` review.**
- [ ] Does this persist anything new to disk? Is it ciphertext, or explicitly non-sensitive (prefs, paths, public keys)? Does it stay out of `localStorage` if it's sensitive?
- [ ] Does this touch auto-lock (App.tsx timer, screen_lock.rs or focus-lock.ts)? Did I verify the **other two** paths still fire on Windows + macOS + Linux?
- [ ] Does this add/remove a Tauri command? Does it use `with_unlocked_db` where applicable? Does it handle `Mutex` poisoning **without panicking**? Is it registered in both `commands/mod.rs` and `generate_handler![]`?
- [ ] Does this touch search? Did I keep the interface and write no plaintext index (Section 9)?
- [ ] Does this add a schema migration? Is it idempotent, transactional, and does it bump `SCHEMA_VERSION`? Did I decide `min_reader_version` (migration step **and** `create_schema`) and update the `db/schema/compat.rs` tripwire?
- [ ] Does this change CSP or `dangerousDisableAssetCspModification`? Did I test text alignment in a **production build** (not dev)?
- [ ] Does this add a Tauri capability? Is it strictly necessary, scoped, and documented in `SECURITY.md`?
- [ ] Does this read `MINI_DIARIUM_E2E*` env vars **outside** `src-tauri/src/lib.rs` setup? Move the read to `lib.rs`.
- [ ] Does this add a new file-read command? Explicit extension allowlist + size cap?
- [ ] Does this touch import or print? Do file imports still go through `EntrySink::add`, and Markdown import and the print layer through `sanitizeEntryHtml`?
- [ ] Does this touch `remove_auth_method`? Is the last-slot guard still intact?
- [ ] Does this touch `require_all_auth` enforcement? Are **all** single-method unlock paths still guarded?
- [ ] Does this expand the threat model (sync, share, cloud feature)? **Update `SECURITY.md` *before* shipping.**

## B. New-feature decision framework (from `PHILOSOPHY.md:146-157`)

Six principle questions, plus two Mini-Diarium-specific ones. Answer all eight honestly.

1. **Core or extension?** (Principle 1 — `PHILOSOPHY.md:11-26`)
2. **Security impact / new crypto assumption?** (Principle 2 — `PHILOSOPHY.md:28-44`)
3. **Test coverage possible, fast, deterministic, offline?** (Principle 3 — `PHILOSOPHY.md:47-64`)
4. **Does it affect import/export or create lock-in?** (Principle 4 — `PHILOSOPHY.md:67-88`)
5. **Scope creep vs. focused journaling?** (Principle 5 — `PHILOSOPHY.md:92-117`)
6. **Simplicity cost vs. benefit?** (Principle 6 — `PHILOSOPHY.md:121-142`)
7. **Does this require a schema migration?** Plan it up-front; bump `SCHEMA_VERSION`; write the migration step.
8. **Does this expose anything to the frontend that was previously backend-only?** Audit `mapTauriError` coverage at every new call site.

If any principle is violated without strong justification → reconsider.

---

## C. Tests that must stay green for security-critical changes

Security-critical changes to the listed surfaces must keep these test suites green. If a test fails, **do not delete or weaken the test** — it is asserting an invariant. Fix the code instead.

| Suite | Command | What it asserts |
|---|---|---|
| Cipher round-trip + tamper | `cargo test --workspace crypto::cipher` | Encrypt/decrypt round-trip, ciphertext-uniqueness (per-call random nonce), tag-mismatch on tampered ciphertext, tag-mismatch on tampered nonce, wrong-key rejection (`crypto/cipher.rs`). |
| Password hash + verify | `cargo test --workspace crypto::password` | Argon2id parameter shape (`m=65536`, `t=3`, `p=4` literal in PHC string), hash determinism for same salt, salt uniqueness, unicode + empty-string passwords, wrong-password rejection (`crypto/password.rs`). |
| Auth slots round-trip | `cargo test --workspace auth` | Wrap/unwrap of master key for password, keypair, and auto-key methods; last-slot guard; `change_password` re-wraps without entry re-encryption. |
| File-read allowlists | `cargo test --workspace files` | `read_file_bytes` rejects non-image extensions; `read_text_file` rejects non-`.md` and oversized files (`commands/files.rs`). |
| Schema + migration | `cargo test --workspace db::schema` | Schema creation; migrations idempotent. |
| Frontend error mapping | `bun run test:run -- errors` | `mapTauriError` strips paths and OS codes; passes through user-friendly `"file is too large"` (see `errors.ts`). |
| E2E unlock + lock + re-unlock | `bun run test:e2e:local` | Critical user flow: create journal, lock, unlock again. End-to-end against the real binary. |

If a security change makes one of these assertions impossible to keep, that is a signal to **stop and discuss with the user** — not to delete the test. The `crypto/*` and `journal/unlock_password` benchmarks (`benchmarks/AGENTS.md`) are also a useful sanity check that performance hasn't degraded after a crypto-parameter change.

---

## References (deep-read map)

Compact pointers — do not duplicate content from these.

- `PHILOSOPHY.md` — six principles + non-negotiables (authoritative)
- `SECURITY.md` — threat model, crypto architecture, known limitations (authoritative)
- `docs/decisions/2026-04-passwordless-journal.md` — Option B-prime rationale; threat-model shift; future migration to OS keychain
- `AGENTS.md` (root) — Security Rules, cross-cutting conventions
- `src-tauri/AGENTS.md` — backend security rules; Tauri command pattern; FTS removal (Gotcha #1); auth slots (Gotcha #5); plugin registry init (Gotcha #6); Rhai reserved keyword (Gotcha #7); Rhai `sync` feature (Gotcha #8); search-implementation constraints
- `src/AGENTS.md` — frontend error handling; `mapTauriError` pattern; base64 images in encrypted text field (Gotcha #6); three localStorage keys (Gotcha #7); `dangerousDisableAssetCspModification` (Gotcha #8)
- `docs/diagrams/unlock.mmd`, `docs/diagrams/architecture.svg` — visual walkthroughs of unlock flow and layered architecture
- `CHANGELOG.md` — `### Security` sections per release (v0.2.0 FTS removal; v0.3.0 zeroization; v0.4.19 mandatory multi-auth; etc.)
