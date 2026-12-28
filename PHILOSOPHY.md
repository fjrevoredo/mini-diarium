# PHILOSOPHY.md

_Last updated: 2026-12-22, applies to v0.4.0+_

This document defines the guiding principles for Fenmark. Every feature decision, architectural choice, and contribution must align with these values. When in doubt, refer back here.

---

## Part I: Philosophy

### 1. Small and Extensible Core

Fenmark is built around a minimal, hardened core focused on **safety and performance**. The core handles encryption, data storage, and authentication. Nothing more.

**What this means:**
- Core features must be essential to the primary use case: writing and protecting diary entries
- Experimental features, integrations, and UI enhancements belong in extensions
- Extensions can fail, be removed, or become unmaintained without compromising the core
- The attack surface remains small and auditable

**When considering a new feature, ask:**
- Does this belong in the core, or could it be an extension?
- Would removing this feature break the fundamental purpose of the app?
- Does this increase the security surface we must defend?

---

### 2. Boring Security

We use **battle-tested, industry-standard security practices**. No custom cryptography, no experimental protocols, no clever inventions.

**What this means:**
- AES-256-GCM for symmetric encryption
- Argon2id for password derivation (OWASP-compliant parameters)
- X25519 ECDH for key-file authentication
- Established, audited libraries only
- Memory zeroization on all exit paths (both success and error branches)
- No network access, no remote sync, no cloud features

**Security decisions prioritize:**
1. Known-good solutions over novel approaches
2. Conservative parameters over aggressive optimization
3. Simplicity over flexibility when they conflict

---

### 3. Testing Pyramid

Testing follows the classic pyramid: many unit tests, some integration tests, a couple of end-to-end tests, and performance benchmarks on security-critical hot paths.

**Rationale:**
- Unit tests are fast, isolated, and catch regressions early
- Integration tests verify component boundaries (crypto vs. storage, UI vs. backend)
- E2E tests confirm critical user flows work end-to-end
- Performance benchmarks track throughput of security-critical hot paths over time

**Guidelines:**
- Every encryption/decryption function must have unit tests
- Every Tauri command should have an integration test
- Core user flows (unlock, write, lock, unlock again) need E2E coverage
- Hot paths (cipher operations, DB reads/writes) must have criterion benchmarks
- Benchmarks track trends and alert on large regressions but do not block CI
- Tests must not require network access or external services, and benchmarks must not either

---

### 4. Easy In, Easy Out

Users should feel safe adopting Fenmark, knowing they can leave whenever they want with their data intact.

**Import:**
- Support common journal formats from other tools
- Preserve imported entries faithfully; do not merge same-date entries implicitly
- Make onboarding frictionless: no account creation, no server setup

**Export:**
- Support portable, human-readable formats
- Provide an extension point for custom exporters
- Allow users to script their own export pipelines
- Never lock features behind proprietary formats

JSON is the structural export path. Markdown is a human-readable, best-effort conversion of stored HTML.

**No lock-in:**
- Data stays in a documented, open schema
- Encryption uses standard algorithms with no proprietary wrapping
- If Fenmark becomes unmaintained, users can decrypt and migrate with standard tools
- Users should stay because they want to, not because they're trapped

---

### 5. Focused Scope

Fenmark serves one purpose exceptionally well: **private, encrypted journaling**. We don't try to accommodate every possible use case.

**What we do:**
- Encrypted diary entries with rich-text support and statistics
- Calendar-based navigation
- Multiple authentication methods (password, key files)
- Import/export and local extensibility
- Cross-platform desktop support

**What we don't do:**
- Social features (sharing, comments, collaboration)
- Cloud sync (by design; offline only, but you can put the `.db` or the backup folder in any cloud-synced folder)
- Task management, habit tracking, goal setting
- Media galleries beyond basic embedded images
- No in-app store, open uploads, accounts, payments, ratings or download tracking. A curated catalog of free, open-source journaling plugins on the website is allowed: every version is reviewed as source code, each plugin is a local file that works without the catalog, and the app never connects to it.

**When evaluating feature requests:**
- Does this serve the core journaling use case?
- Would this expand the threat model?
- Could this be an extension instead?
- Are we the right tool for this, or should the user find a specialized app?

**"Your tool doesn't do X, I'll use Y instead."**
→ Then go use Y. We'd rather excel at journaling than be mediocre at everything.

---

### 6. Simple is Good

Simplicity is a feature, not a limitation. Every line of code is a maintenance burden and a potential attack vector.

**Prefer:**
- Direct solutions over abstraction layers
- Explicit code over clever shortcuts
- Fewer dependencies over feature-rich frameworks
- Clear naming over terse abbreviations
- Flat structures over deep hierarchies

**Avoid:**
- Magic configuration files with dozens of options
- Deep inheritance trees or trait-heavy designs
- Microservices when a single binary works
- Premature optimization

**When complexity is justified:**
- Security: some protections (e.g. memory zeroization) require careful, non-obvious handling
- Cross-platform support: OS differences sometimes require platform-specific code paths
- Cryptographic correctness: using established libraries is simpler than any alternative
- Core extensibility: the mechanism that enables extensions adds overhead, but it is the deliberate implementation of Principle 1

---

## Decision Framework

When proposing or reviewing changes, validate against all six principles:

1. **Core vs. Extension?** Does this belong in the core, or is it better as an extension?
2. **Security Impact?** Does this introduce new cryptographic assumptions or expand the attack surface?
3. **Test Coverage?** Can we write fast, deterministic tests for this?
4. **Data Portability?** Does this affect import/export or create lock-in?
5. **Scope Creep?** Does this align with focused journaling, or are we building a different app?
6. **Simplicity Cost?** Does this add complexity that outweighs the benefit?

If any principle is violated without strong justification, the proposal should be reconsidered.

---

## Non-Negotiables

Some principles are absolute:

- **No network access.** Fenmark never initiates any network connection; no telemetry, no update checks, no sync, no analytics. When you click a help, documentation or plugin catalog link, the OS opener hands the URL to your system browser; Fenmark makes no network call itself. The browser's subsequent connection is entirely independent of this app. You can select a backup folder that is on a network drive, a mounted share or a cloud-synced folder. Fenmark then reads and writes files through the operating system, as it does for a local folder. It opens no network connection itself, asks for no server address and stores no network credentials. The operating system or your sync software moves the data, and only the backups, in which your writing is encrypted, and a small file that describes them (dates, triggers, sizes, checksums and a random journal identifier) go to that folder.
- **No custom cryptography.** Use standard algorithms and established libraries only.
- **No password recovery.** Password recovery requires either storing the master key in recoverable form (weakening the encryption guarantee) or trusting a third-party service (violating the no-network principle). Neither is acceptable. If you lose all credentials, your data is inaccessible; this is the correct security outcome. To mitigate accidental lockout, register a second authentication method as a backup.
- **No vendor lock-in.** Users must be able to export and migrate their data freely at any time.
- **Honest threat documentation.** Security claims must be accurate and scoped. Document what IS protected (data at rest, no network leakage) and what is NOT (a compromised OS, physical access while unlocked, coercion). Never overstate the security model.

---

## Closing Thoughts

Fenmark is intentionally small. It does one thing well: keeping your journal private, secure, and portable. If a feature doesn't serve that goal, it doesn't belong here.

---
---

## Part II: Implementation Guide

This section explains how each principle from Part I translates into concrete decisions in the codebase. It is the "how" to Part I's "what and why". Keep this section updated as the architecture evolves.

---

### Principle 1: Extensions in Practice

"Extension" and "plugin" are used interchangeably in this codebase. The implementation lives in `crates/mini-diarium-core/src/plugin/`.

Extensions are defined as Rust traits:

```rust
// crates/mini-diarium-core/src/plugin/mod.rs
pub trait ImportPlugin: Send + Sync {
    fn info(&self) -> PluginInfo;
    fn parse(&self, content: &str) -> Result<Vec<DiaryEntry>, String>;
}
pub trait ExportPlugin: Send + Sync {
    fn info(&self) -> PluginInfo;
    fn export(&self, entries: Vec<DiaryEntry>) -> Result<String, String>;
}
```

Any extension that fails returns `Err(String)`; it cannot panic the core. Built-in formats (Mini Diary, Day One JSON/TXT, jrnl, JSON export, Markdown export) all implement the same traits as user-provided extensions, so there is no privileged "built-in" path.

User Rhai scripts placed in `<app_data_dir>/plugins/` (one folder for all journals) are auto-discovered at startup by `crates/mini-diarium-core/src/plugin/rhai_loader/` and registered alongside built-in plugins. This is the concrete mechanism behind "allow users to script their own export pipelines" (Principle 4).

Both `ImportOverlay.tsx` and `ExportOverlay.tsx` are wired to the plugin registry via `listImportPlugins`/`runImportPlugin` and `listExportPlugins`/`runExportPlugin`. Adding a new built-in or user-provided format requires no UI changes.

---

### Principle 2: Security Implementation

**Algorithms and libraries** (declared in `crates/mini-diarium-crypto/Cargo.toml`, the Tauri-free, `rusqlite`-free cryptographic crate; `x25519-dalek`/`hkdf`/`zeroize` are also declared in the `crates/mini-diarium-core/Cargo.toml` business layer, which uses them in the db path):
- Symmetric encryption: `aes-gcm = "0.11"` (AES-256-GCM with per-entry random nonces, `crates/mini-diarium-crypto/src/crypto/cipher.rs`)
- Password KDF: `argon2` (Argon2id with m=65536 KiB / 64 MB, t=3, p=4, `crates/mini-diarium-crypto/src/crypto/password.rs:7-10`; these parameters exceed OWASP minimums)
- Key-file auth: `x25519-dalek = "3"` + `hkdf = "0.13"` (X25519 ECIES, `crates/mini-diarium-crypto/src/auth/keypair.rs`)
- Zeroization: `zeroize` crate with `ZeroizeOnDrop` derive macro

**Zeroization layers** (defense-in-depth, not a single mechanism):
1. `SecretBytes` newtype in `crates/mini-diarium-crypto/src/auth/mod.rs` (re-exported by `mini-diarium-core`): `#[derive(ZeroizeOnDrop)]` ensures automatic cleanup on drop regardless of whether the caller remembers to zeroize
2. Explicit `.zeroize()` calls on password strings in `crypto/password.rs` on both the success path (line 60) and the error path (line 103)
3. `SecretBytes` implements `Debug` as `SecretBytes([REDACTED; N])`, preventing key material from leaking into logs

**No-network enforcement**: verified at the dependency level. Neither `src-tauri/Cargo.toml` (app crate) nor `crates/mini-diarium-core/Cargo.toml` (business-layer crate) contains `reqwest`, `hyper`, `socket2`, `ureq`, or equivalent crate. The constraint cannot be accidentally violated without a visible change to one of the two `Cargo.toml` manifests (both scanned by `scripts/check-no-network.ps1`).

---

### Principle 3: Test Infrastructure

**Current coverage** (run the suite for current counts):

| Layer | How to run |
|---|---|
| Backend unit + integration | `cargo test --workspace` (app crate + `mini-diarium-core`) |
| Frontend unit | `bun run test:run` |
| E2E | `bun run test:e2e:local` |
| Benchmarks | `cargo bench -p fenmark-bench` / `bun run bench` |

**E2E stack**: WebdriverIO v9 + tauri-driver (official Tauri bridge) against the real compiled binary. Config: `wdio.conf.ts` (root). Specs: `e2e/specs/`. Test isolation: each run creates a fresh OS temp directory passed to the app via `MINI_DIARIUM_DATA_DIR`; `lib.rs` uses this as the diary path when set, with no effect on production builds. Run the full suite (build + run): `bun run test:e2e:local`. Run suite only (binary already built): `bun run test:e2e`.

**Benchmark stack**: criterion 0.8 in `crates/fenmark-bench/` for the actions that a user waits for and for the AES-256-GCM cipher. CI compares each push to `master` with the latest release on the same runner, and alerts on a slowdown of more than 25% without blocking the build. Each release gets a permanent snapshot. Results are JSON files in `gh-pages`. See `benchmarks/AGENTS.md` for the full guide.

**Known gap**: Some frontend components have no direct unit tests, for example `Sidebar`, `RemoveJournalDialog`, `InstallPluginDialog` and `JobProgress`. The coverage thresholds in `vitest.config.ts` are a minimum for the full frontend, so they do not show a gap in one component.

---

### Principle 4: Data Portability in Practice

**Import formats** (each in its own `crates/mini-diarium-core/src/import/` module):
- Mini Diary JSON (`minidiary.rs`)
- Day One JSON (`dayone.rs`)
- Day One TXT (`dayone_txt.rs`)
- jrnl JSON (`jrnl.rs`)

Imports preserve source entries as separate records. If imported data lands on a date that already has entries, Fenmark creates additional entries for that date rather than merging content heuristically.

**Export formats** (each in `crates/mini-diarium-core/src/export/`):
- JSON: structured export with entry IDs
- Markdown: HTML-to-Markdown conversion for readable export

**Adding a new format** follows the Import Parser Pattern in `src-tauri/AGENTS.md`: one `*.rs` parser module in the core crate, and one `ImportPlugin` wrapper in `plugin/builtins.rs`, registered in `register_all()`. No new Tauri command is needed. The UI (`ImportOverlay.tsx`) picks it up automatically via `listImportPlugins`; no UI change needed.

**Schema**: documented in `crates/mini-diarium-core/src/db/schema/` (mod.rs, create.rs, open.rs, legacy.rs, migrations/) with full migration history. Current version: `SCHEMA_VERSION` in `mod.rs` (v16 in December 2026); the changes in each version are in `docs/SCHEMA_HISTORY.md`. Entries use stable integer IDs and support multiple entries per day. AES-256-GCM with standard key derivation; decryptable with any standard crypto toolkit given the password.

---

### Principle 5: Scope Enforcement

The current component set across `src/components/` covers auth, calendar, editor, layout, overlays, and the preserved search interface. Nothing outside journaling scope exists. Features shipped through v0.4.3, including multiple journals, multiple entries per day, richer editing, and local plugin-based import/export, still pass the six Decision Framework questions.

The plugin rule in Part I keeps distribution outside the app: the website can list reviewed plugins, the user's browser downloads the file, and the app only reads local files. Rhai scripts in `<app_data_dir>/plugins/` are user-controlled and offline, whether they come from the catalog or not. See [the decision record](docs/decisions/2026-12-plugin-catalog.md).

---

### Principle 6: Simplicity in Practice

- **State**: 8 signal modules (`src/state/`). No Redux, Zustand, derived-state middleware, or selector layers.
- **Database**: direct `rusqlite` queries in `crates/mini-diarium-core/src/db/queries/` (entries.rs, tags.rs, auth_slots.rs, db_settings.rs). No ORM, no query builder, no migration framework beyond the inline schema version check.
- **Dependencies**: the runtime dependency set (split across the app crate's `src-tauri/Cargo.toml` and the business layer's `crates/mini-diarium-core/Cargo.toml`) is intentionally lean for a cryptographic desktop app.
- **Justified complexity examples**: `src-tauri/src/screen_lock.rs` uses platform-specific Win32 event hooks (Windows) and equivalent macOS hooks for session-lock detection; this is necessary for auto-lock, not gold-plating. The Rhai scripting engine (`crates/mini-diarium-core/src/plugin/rhai_loader/`) adds binary size but is the only way to deliver user-scriptable extensions without requiring a recompile.
