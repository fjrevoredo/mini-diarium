# Flatpak home and removable-media permissions and unreachable-journal screens (#370, TODO-0198 + TODO-0202)

## Metadata

- Plan Status: IN PROGRESS
- Plan Format: manual-planning v2.1.0
- Template: milestoned
- Tracking: tracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-24 01:41 UTC
- State: Milestone 1 (TODO-0202) is complete and committed on master, with the corrections of an external review (DEC-004). Milestone 2 (TODO-0198) is on hold for Flathub (DEC-002).
- Green / Red: all pre-flight checks green on 2026-12-24 (cargo 1456, Vitest 1829, E2E 10/10 files, diff coverage 92.3%)
- Next runnable: none
- Live environment: none
- Next IDs: Task 3.4; DEC-005
- Risks: Unix-only tests run only in Linux CI. ci/crap-baseline.json still names the deleted diary_exists: check the CRAP gate in CI. A Flathub moderator can reject the Milestone 2 permissions.
- Stop: gate — Milestone 2 starts only when the maintainer lifts the hold. Never post to GitHub without the maintainer's approval.

## Context For A Clean Session

**Update 2026-12-24 (DEC-002): the plan has two independent parts.**

- **Milestone 1 (TODO-0202)** ships alone from `master`. It needs no Flathub approval and nothing from Milestone 2.
- **Milestone 2 and Task 3.1 (TODO-0198)** are on hold until there is clear guidance from Flathub. Most of the work of
  Tasks 2.1, 2.3 and 2.4 exists on the branch `handover/issue-370-flatpak-repro`; the manifest change does not.
- This plan first used the IDs TODO-0164 (now TODO-0202) and TODO-0163 (now TODO-0198). The branch still uses the old IDs.
- The line numbers below are from 2026-11-03 and are stale. Find the code by name. Known changes: `is_portal_path` is
  in `crates/mini-diarium-core/src/config.rs`, and there are now 10 locales (`en.ts` and 9 JSON files, with `ja.json`).

Issue #370 (Flathub build): **+ Open Existing** refuses a `.db` outside the sandbox. The root-cause study covers the
portal limits, SQLite-on-portal behaviour, and Flatpak smoke tests; the findings are summarised below.
Short version:

- Document-portal grants (`/run/user/<uid>/doc/…`) cannot meet "the journal opens after a reboot with no user action":
  a file grant cannot make sibling files or `backups/`; every grant breaks after a reboot on ecryptfs/btrfs/LVM with
  xdg-desktop-portal < 1.21.2; SQLite fails on the portal mount with portal < 1.19.0 (Ubuntu 24.04 has 1.18.4).
- A static `--filesystem=home` permission gives real host paths that survive a reboot (single-branch smoke test).
- The maintainer decided on 2026-11-03: add `--filesystem=home`; ship TODO-0202 in the same release **or an earlier one** (DEC-002), because an
  older version or a removed permission makes a journal under `$HOME` unreachable, and today that shows the
  "create a password" screen.
- Scope extended by the maintainer on 2026-11-03 (DEC-001) after the #370 reporter's answers: the reporter's journal is
  on a USB drive (vfat) at `/run/media/<user>/…`, outside `$HOME`. The permission set is now
  `--filesystem=home`, `--filesystem=/run/media`, `--filesystem=/media`, `--filesystem=/mnt` (udisks2 mounts removable
  drives under `/run/media/<user>` on Fedora/Arch-style systems and under `/media/<user>` on Debian/Ubuntu; `/mnt` is
  the usual manual mount point). The rest of this plan says "the granted areas" for these four.
- TODO-0202 answer (maintainer, 2026-11-03): folder reachable + file missing → a "journal file not found" screen with
  Back, Remove from list, and an explicit "Create a new journal here" button. The normal create screen shows only
  directly after **+ Create New**.

- Repository: `mini-diarium` (trunk-based project). Changes at plan time included `docs/todo/TODO.md`
  (TODO-0202 added). Leave the unrelated `docs/newsletter/2026-11-03-v0.8.0-fenmark.md` untouched.
- Stack: Tauri v2, SolidJS, Rust workspace (`crates/mini-diarium-crypto` → `crates/mini-diarium-core` → `src-tauri`).
- Exact commands (Bash tool is Git Bash: use the PowerShell tool for `bun`, or `MSYS_NO_PATHCONV=1 cmd.exe /c "…"`):
  - Test: `cargo test --workspace`; `bun run test:run`
  - Lint: `bun run lint` (7 warnings are pre-existing); `cargo clippy --workspace --all-targets --quiet -- -D warnings`
  - E2E: `bun run test:e2e:local` (builds, then runs)
  - Type-check: `bun run type-check`
  - Locales: `bun run validate:locales`
  - Coverage gate: `bun run coverage:diff -- --working-tree`
  - Website: `bun run website:build-static` (PowerShell tool) after any `website/docs-src` change

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Existence check | `diary_exists` returns `db_path.exists()` (false on every error) | `src-tauri/src/commands/auth/auth_core.rs:331-337` |
| Create refuses existing file only | `create_diary` checks `db_path.exists()` | `auth_core.rs:264-275` |
| Frontend wrapper | `journalExists()` → `diary_exists` | `src/lib/tauri/auth.ts:16-18` |
| `no-journal` state set | `refreshAuthState` and `initializeAuth` (auto-unlock path) | `src/state/auth.ts:53-57`, `:90-93` |
| `no-journal` renders `PasswordCreation` | `<Match when={authState() === 'no-journal'}>` | `src/App.tsx:122-124` |
| Create New / Open Existing / select call `refreshAuthState` | after `addJournal` + `switchJournal` | `src/components/auth/JournalPicker.tsx:197-199` (`handleConfirmCreate`), `:242-244` (`handleConfirmOpen`), `:68-69` (`handleOpen`) |
| Startup hides an unreachable journal | `startup_journal_paths` replaces a journal folder that is not `is_dir()` with `app_dir`, so `db_path` becomes `<app_dir>/diary.db` while the active id still names the unreachable journal; a Create would then make a journal in the app folder under the wrong name | `src-tauri/src/commands/auth/auth_journals.rs:40-70` |
| `switch_journal` keeps the real path | no fallback; sets `db_path` from the journal config | `auth_journals.rs:396-423` |
| Passwordless create | `create_diary_auto` also checks only `db_path.exists()` | `auth_core.rs:441-453` |
| E2E reaches the create screen without Create New | `wdio.conf.ts` seeds `config.json` with one journal (`active_journal_id: 'e2e'`) whose folder has no `.db`; `authenticate()` waits for `password-create-input` | `wdio.conf.ts:229-250`, `e2e/specs/helpers.ts:85-107` |
| Legacy migration makes a registered journal with possibly no file | `load_journals` creates "My Journal" from `diary_dir` | `crates/mini-diarium-core/src/config.rs:104-131` |
| CRAP baseline names `diary_exists` | entry in the Rust CRAP baseline | `ci/crap-baseline.json:4378` |
| Clippy command used by the gate | `cargo clippy --workspace --all-targets --quiet -- -D warnings` | `scripts/pre-commit.js:248` |
| `rewrite-manifest.py` does not touch `finish-args` | takes only the commit (`COMMIT` env or argv[1]); no `finish` handling | `grep -n finish flatpak/rewrite-manifest.py` (no match) |
| Local Flatpak build needs generated sources | `flatpak-cargo-generator.py` → `flatpak/cargo-sources.json`, `generate-node-sources.mjs` → `flatpak/node-sources.json`, then `flatpak-builder --user --install …` | `docs/FLATPAK_MAINTENANCE.md:255-272` |
| PRIVACY.md has no Flatpak section | headings: Data Collection, Network Access, Data Storage, Password Handling, Third Parties, Open Source | `grep -n "^#" docs/PRIVACY.md` |
| Portal guard | `check_journal_location` → `"Path is a temporary sandbox location"` | `src-tauri/src/commands/auth/auth_journals.rs:20`, `:127-130` |
| Guard error mapping | regex `/temporary sandbox location/i` → `errors.portalPathRejected` | `src/lib/errors.ts:33`, `:101` |
| Wrong advice to correct | commit `3a20013`: 22 files (locales, `JournalPicker.tsx`, `errors.ts`, docs-src, KI-10, CHANGELOG, TODO) | `git show --stat 3a20013` |
| Manifest permissions | only wayland, fallback-x11, ipc, dri | `flatpak/io.github.fjrevoredo.mini-diarium.yml:10-14` |
| Maintenance rule against `home` | "Do not add … `--filesystem=home` … unless … reviewer-ready justification" | `docs/FLATPAK_MAINTENANCE.md:57-66` |
| Default location with writable Documents | `~/Documents/Fenmark` (else app data folder) | `auth_journals.rs:259-280` |
| Rhai engine | `Engine::new()`, `rhai = { version = "1", features = ["serde"] }` (default module resolver not disabled) | `crates/mini-diarium-core/src/plugin/rhai_loader/runtime.rs:9-10`, `crates/mini-diarium-core/Cargo.toml:49` |
| CHANGELOG has `[Unreleased]` | wrong Flatseal entry at line 40 | `CHANGELOG.md:37-40` |

### Hard constraints

1. Never log a journal path at Info or above (`src-tauri/AGENTS.md` Gotcha #10) — a path in a log leaks private folder names.
2. User-facing errors go through `mapTauriError()` — a raw backend string in the UI breaks i18n and can leak internals.
3. The "Create a new journal here" action must never overwrite an existing file (`create_diary` keeps its "already exists" refusal) — an overwrite destroys a journal.
4. The new filesystem permissions never ship before TODO-0202. TODO-0202 can ship first, alone — the permissions alone make downgrades (and an unplugged drive) show the misleading create screen.
5. The agent never edits `flatpak/*.yml` manifests and never writes text for Flathub PRs or issues — Flathub refuses AI-generated or AI-assisted manifest content.
6. No `git commit` unless asked; commits carry no Claude attribution.
7. All 10 locales get every new key (`validate:locales`) — a missing key fails CI.

## Goal

On Flathub, a journal anywhere under `$HOME`, or on a drive mounted under `/run/media`, `/media` or `/mnt` (for example a
USB drive), is created and opened with its real path and opens again after a reboot or a replug with no user action. On every platform, a saved journal whose location cannot be reached, or whose file is missing, shows a clear
screen instead of the "create a password" screen. All docs and UI text match the real Flatpak behaviour.

## Scope

- TODO-0202: tri-state journal file check in the backend; "unreachable" and "file not found" screens; create screen only after **+ Create New**.
- TODO-0198: `--filesystem=home`, `--filesystem=/run/media`, `--filesystem=/media`, `--filesystem=/mnt` in the manifest; corrected refusal text for portal paths (outside the granted areas); removal of the Flatseal advice from commit `3a20013`.
- Docs: ADR, `FLATPAK_MAINTENANCE.md`, KI-10, PRIVACY.md, `website/docs-src`, CHANGELOG, TODO.
- Flatpak build and smoke test on Linux.

## Non-Goals

- `xdg-documents` or `host` scope; other mount roots (`/srv`, `/opt`, custom paths such as `/data`) stay refused with the portal message.
- Portal-based Open Existing (folder pick, `GetHostPaths`, re-pick flows).
- Migration of pre-0.6.6 portal paths in `config.json` (they behave as before).
- The Flathub release itself (follows `docs/releasing/RELEASING.md`).
- Disabling Rhai `import` (follow-up TODO only, if Task 2.4 finds it reads files).

## Assumptions

- Flatpak keeps the app's own data at `~/.var/app/<id>` with `--filesystem=home`, so `config.json` and sandbox journals keep their paths (verified: the app started on its normal data with the permission).
- `Path::try_exists` (Rust ≥ 1.63) returns `Err` for `EACCES`/broken portal entries and `Ok(false)` only for a confirmed absent file; MSRV is 1.75 (`auth_core.rs:281` comment).
- `flatpak/rewrite-manifest.py` keeps `finish-args` unchanged (check in Task 2.2).
- Flatpak accepts `/run/media`, `/media` and `/mnt` as `--filesystem` paths (not in its reserved list such as `/run/flatpak`, `/run/host`); check against the flatpak `--filesystem` documentation in Task 2.1 and with `flatpak info --file-access` in Task 3.1.
- udisks2 mounts a removable drive at a path built from its label or UUID (`/run/media/<user>/XXXX-CE3X` in #370), so the real path stays the same after a replug. A drive without a label or UUID can get a different path; that case shows the "not reachable" screen (TODO-0202).
- SQLite works on a vfat drive through the real path (no document portal involved). Confirm in Task 3.1.

## Open Questions

- Reporter inquiry (#370): the maintainer asks the reporter questions before any implementation. Record the answers here and revise the plan if they change the scope. Questions posted 2026-11-03: https://github.com/fjrevoredo/mini-diarium/issues/370#issuecomment-6608178676 (update vs. change in access; worked before + reboot; `.db` location; distro/filesystem, flatpak version, `flatpak info`, branches, overrides, portal version). Reporter reply 2026-11-03 15:50Z: "I'll get back to you ASAP" (https://github.com/fjrevoredo/mini-diarium/issues/370#issuecomment-6608471223). **Answers pending; the maintainer decides go/no-go on this plan after they arrive.** Scope triggers for that decision:
  - `.db` outside `$HOME` (second disk, USB drive, `/mnt`, `/media`) → `--filesystem=home` does not fix this reporter's case; re-open the permission choice before go.
  - Problem started after a change in how the journal is opened (moved file, re-added journal, Flatseal) rather than after an update → supports the current diagnosis; no scope change.
  - Worked before, failed after a reboot, on btrfs/LVM/ecryptfs with portal < 1.21.2 → confirms the reboot limitation; no scope change.
  - Existing Flatseal/override or several installed branches → check the override and multi-branch cases before go.
  - Anything that contradicts the documented findings → re-open the design with the maintainer (`mattpocock-skills:grilling`).
  - **Answers received 2026-11-03 16:14Z** (https://github.com/fjrevoredo/mini-diarium/issues/370#issuecomment-6609200245). The reporter's numbers 4–8 are one lower than our questions 5–9; mapped here to our numbers:
    - Q1: "the problem occured after an update from the Flatpak repo." Moving the `.db` into the default folder "seemed to work just fine".
    - Q2: worked before; version unknown (Flathub auto-updates). Same journal opens on Windows 11 with v0.7.8. Reboot between "worked" and "failed": not answered.
    - Q3: **`.db` is on a portable USB drive.** Exact mount path not given.
    - Q4: distribution and filesystem not answered. Portal `1.21.1+ds-1ubuntu3.1` → probably Ubuntu 26.04 LTS.
    - Q5: flatpak 1.16.6. Q6: `stable` 0.8.0 from flathub, system installation, commit `b2c8eac2…` (2026-11-02), runtime `org.gnome.Platform/50`. Q7: one branch only (`stable`).
    - Q8: user override exists: `[Context] shared=!ipc; sockets=!fallback-x11;!x11` (no filesystem entries). System override: empty.
    - Q9: xdg-desktop-portal `1.21.1+ds-1ubuntu3.1` (< 1.21.2: grants break after reboot on btrfs/LVM/ecryptfs).
  - **Triggers hit:** `.db` outside `$HOME` → `--filesystem=home` alone does **not** fix this reporter's case; the permission choice is open again. The user override removes IPC and X11 only; it does not explain the file refusal, but the "update" may in fact be the first start after the override or a reboot (not verified). One branch → the multi-branch pitfall does not apply.
  - Probable chain (not verified): journal added through the file chooser before v0.6.6 (portal path saved in `config.json`; the portal refusal runs only on add/move, `auth_journals.rs:187`, `auth_directory.rs:152`) → grant broke (reboot on portal < 1.21.2, or USB remount) → create screen → Open Existing refused. Follow-up posted 2026-11-03 to verify (saved `path`/`db_filename`, `lsblk -f` mount point and filesystem, reboot or replug): https://github.com/fjrevoredo/mini-diarium/issues/370#issuecomment-6610398722. **Answers pending.** A `/run/user/…/doc/` path confirms the chain; a `/media/…` path disproves it.
  - **Follow-up answers 2026-11-03 20:37Z** (https://github.com/fjrevoredo/mini-diarium/issues/370#issuecomment-6614861417): (1) `config.json` has one path only, `/home/<user>/.var/app/io.github.fjrevoredo.mini-diarium/data/com.minidiarium/journals` (the default folder they moved the `.db` into; the USB journal entry is gone, so the saved path cannot confirm or disprove the portal chain); (2) USB drive `sda1`, **vfat**, mounted at **`/run/media/<user>/XXXX-CE3X`**; (3) yes, a restart or replug happened between "worked" and "failed"; they also removed and reinstalled the app. Reading: a restart/replug happened, and vfat has no stable inode numbers, so a document-portal grant to a file on it is not expected to survive a remount — consistent with the chain, not proof. Scope: a fix for this case needs `/run/media` (and, for other distros, `/media`, `/mnt`) in addition to `home`.
  - **Resolved 2026-11-03:** the maintainer chose `home` + `/run/media` + `/media` + `/mnt` (DEC-001). Go on the plan with this scope.
  - Background for the comment: the maintainer stated that nothing in the update changed file access (manifest `finish-args` unchanged; the portal refusal exists since v0.6.6, `ac7b2eb`).
- **Flathub approval research (2026-11-03):** the change passes the linter; a moderator reviews the permission diff and holds the build until approved; a moderator offered "only home and media access" as acceptable in flathub/flathub#10100. Approval is likely, not certain. New constraint from the Flathub generative-AI policy. **Answered by the maintainer 2026-11-03:**
  - (a) Yes: the maintainer writes the four manifest lines (Task 2.2) and the Flathub PR justification; no agent edit.
  - (b) CI as usual: `flathub-publish.yml` opens the Flathub PR; the maintainer adds their own justification comment on it.
  - (c) Risk accepted: proceed, answer moderator questions if they come; no prior question on Flathub Discourse/Matrix.
- Missing file in a reachable folder: answered 2026-11-03 — "journal file not found" screen with Back, Remove, and an explicit "Create a new journal here"; create screen only directly after **+ Create New**.

## Milestones

### Milestone 1: Unreachable and missing journal screens (TODO-0202)

- Status: COMPLETED
- Purpose: Remove the misleading create screen. This milestone ships alone (DEC-002).
- Exit Criteria: All `## Pre-flight Checks` pass and TODO-0202 is closed. A saved journal with an unreachable folder or a missing file shows the new screens on all paths into `no-journal` (select, startup, auto-unlock); **+ Create New** still reaches `PasswordCreation`; backend, frontend and E2E tests green.

#### Task 1.1: Backend tri-state journal file check

- Status: COMPLETED
- Depends On: none
- Objective: The backend reports `present`, `absent` (folder is a reachable directory, file confirmed absent) or `unreachable`, and never swaps an unreachable journal for the app folder.
- Steps:
  1. Write failing Rust tests first: file present → `present`; folder exists, no file → `absent`; folder missing → `unreachable`; a directory where the file must be → `unreachable`; on Unix, folder without read/exec permission → `unreachable` (`#[cfg(unix)]`); a portal path (`is_portal_path`) whose file is absent → `unreachable` (a portal folder cannot take a new journal); `startup_journal_paths` with an active journal whose folder is missing keeps that journal's path (not `app_dir`).
  2. Add a pure helper `journal_file_state(db_path) -> JournalFileState` in `auth_core.rs` using `parent.try_exists()` + `is_dir()` and `db_path.try_exists()` + `is_file()`, plus the portal rule (reuse `is_portal_path`, `auth_journals.rs:20`).
  3. Replace `diary_exists` with a command `journal_file_state` returning the tri-state as a string enum (serde `rename_all = "lowercase"`); register it in `src-tauri/src/lib.rs` `generate_handler![]` (replaces `:342`); delete `diary_exists`.
  4. `create_diary` (`auth_core.rs:265`) and `create_diary_auto` (`:441`): refuse with `"Journal location is not reachable"` unless the state is `absent`; keep the "already exists" refusal for `present`.
  5. `startup_journal_paths` (`auth_journals.rs:40-70`): when a saved active journal exists, keep its path even if the folder is not reachable; keep the `app_dir` fallback only for the no-journal and legacy cases. Before the change, grep the startup code in `src-tauri/src/lib.rs` (backup rotation, screen-lock setup) for uses of `db_path` before unlock and confirm a missing folder does not panic or create folders.
  6. Log only the state at Debug, never the path at Info+.
- Validation: `cargo test --workspace` — the new tests fail before steps 2–5 and pass after; clippy command from Context clean.
- Notes: Files: `src-tauri/src/commands/auth/auth_core.rs`, `auth_journals.rs`, `src-tauri/src/lib.rs`. The CRAP baseline (`ci/crap-baseline.json:4378`) names `diary_exists`; do not raise a baseline ([Rust CRAP gate](../best-practices/CI_BEST_PRACTICES.md#rust-crap-gate)); check CI after the push. Commit: `fix(auth): report unreachable journal locations (TODO-0202)`.

#### Task 1.2: Frontend screens and create-flow flag

- Status: COMPLETED
- Depends On: 1.1
- Objective: `unreachable` and non-create `absent` never show `PasswordCreation`.
- Steps:
  1. Failing tests first: `src/state/auth.test.ts` (`refreshAuthState()` with `absent` → `journal-missing`; with `{ expectNew: true }` and `absent` → `no-journal`; `unreachable` → `journal-unreachable`; `initializeAuth` auto-unlock path with `unreachable` → `journal-unreachable`); update the mocks in `src/state/auth-session-boundary.test.ts:8,97,178` and the wrapper test `src/lib/tauri/auth.test.ts:57-60`; component test for the new screen.
  2. `src/lib/tauri/auth.ts:16-18`: replace `journalExists()` with `journalFileState(): Promise<'present' | 'absent' | 'unreachable'>`.
  3. `src/state/auth.ts`: extend `AuthState` (`:14-15`) with `journal-missing` and `journal-unreachable`; `refreshAuthState(opts?: { expectNew?: boolean })` (`:51`); update `initializeAuth` (`:90-93`).
  4. `JournalPicker.tsx:199` (`handleConfirmCreate`) calls `refreshAuthState({ expectNew: true })`; `handleConfirmOpen` (`:244`) and `handleOpen` (`:69`) keep the default.
  5. New component `src/components/auth/JournalUnavailable.tsx` for both states: journal name, path (from `get_diary_path`, `auth_core.rs:351`), short recovery steps (connect the drive, check the folder; do not name folders that Flatpak permits, because the permissions of Milestone 2 are not released), buttons Back to journal list (`journal-select`) and Remove from list (reuse `removeJournal`, `src/state/journals.ts:37`, then `journal-select`); `journal-missing` also has "Create a new journal here" → `setAuthState('no-journal')`. Wire in `src/App.tsx` next to `:122`.
  6. `data-testid`s: `journal-unavailable-screen`, `journal-missing-create-button`; add both to the table in `src/AGENTS.md`.
  7. E2E: the seeded E2E journal has no `.db`, so clean mode now opens on the missing screen. Update `authenticate()` (`e2e/specs/helpers.ts:85-107`) to click `journal-missing-create-button` when it shows, then continue on the create screen. This also gives the new screen E2E coverage.
  8. i18n keys in `src/i18n/locales/en.ts` and all 9 JSON locales.
- Validation: `bun run test:run`, `bun run type-check`, `bun run lint` (no new warnings), `bun run validate:locales`, `bun run test:e2e:local` (clean lane green).
- Notes: Commit: `fix(auth): show unreachable and missing journal screens (TODO-0202)`. Results: Vitest 1829 passed, E2E 10/10 spec files, checked before the corrections of DEC-004 in the real app (missing, unreachable, local-only, remove, create here, refusal to overwrite). Not run here: the `#[cfg(unix)]` tests; check them in CI.

#### Task 1.3: TODO-0202 docs

- Status: COMPLETED
- Depends On: 1.2
- Objective: Users can find what the new screens mean.
- Steps:
  1. Add a short section to `website/docs-src/10-faq.md` (and a pointer from the journals part of `00-getting-started.md`) for "journal file not found" and "journal location not reachable".
  2. CHANGELOG `[Unreleased]` → `### Fixed` entry for TODO-0202.
  3. Run every item in `## Pre-flight Checks`, then close TODO-0202 with the `todo-manager` skill.
- Validation: `bun run website:build-static` (PowerShell tool) runs clean; `git diff --stat website/` shows only expected pages + `sitemap.xml`.
- Notes: Commit with Task 1.2 or separately: `docs: unreachable journal screens (TODO-0202)`.

### Milestone 2: Flatpak filesystem permissions and corrected guidance (TODO-0198)

- Status: BLOCKED — on hold until there is clear guidance from Flathub (DEC-002)
- Purpose: Give Flathub users durable real paths and remove the wrong "temporary" / Flatseal guidance.
- Exit Criteria: The manifest has `--filesystem=home`, `--filesystem=/run/media`, `--filesystem=/media` and `--filesystem=/mnt`; the portal-path refusal text says the location is outside the home folder and the drive folders; no Flatseal advice remains (`grep -ri flatseal src website/docs-src docs/KNOWN_ISSUES.md` finds only intended mentions); docs state the permission honestly.

#### Task 2.1: Decision record and maintenance guide

- Status: TO BE DONE
- Depends On: none
- Objective: The permission change has a written reason that a Flathub reviewer can read.
- Steps:
  1. Write `docs/decisions/2026-11-flatpak-home-permission.md`: problem (a file grant cannot make sibling files or `backups/`; grants break after a reboot on ecryptfs/btrfs/LVM with xdg-desktop-portal < 1.21.2; SQLite < 1.19 on the portal mount), portal version table, smoke-test evidence, #370 evidence (journal on a vfat USB drive at `/run/media/<user>/…`; restart/replug before the failure), scope choice (`home` + `/run/media` + `/media` + `/mnt` over `xdg-documents`/`host`; PHILOSOPHY §5 sync folders; removable drives), cost (now also every mounted drive), downgrade and unplugged-drive risk and TODO-0202, revisit trigger (portal ≥ 1.21.2 common on LTS). Verify against the flatpak `--filesystem` docs that the three mount paths are allowed values. Answer the moderator's first likely question explicitly: why a **folder** portal grant is not enough (fixes sibling files, not reboot persistence, not SQLite < 1.19, not vfat replug). Record that `/mnt` is the first entry to drop if a moderator asks.
  2. Add it to the index in `docs/decisions/README.md`.
  3. Update `docs/FLATPAK_MAINTENANCE.md:57-66`: list the four `--filesystem` entries, replace the prohibition with the justification text and a pointer to the ADR; record the two-branch pitfall and the reboot bug in the smoke-test section.
- Validation: Inspection: ADR links resolve; `FLATPAK_MAINTENANCE.md` no longer says "currently passes review with no broad filesystem permission".
- Notes: Commit: `docs(flatpak): decision record for the home permission (#370)`.

#### Task 2.2: Manifest permission

- Status: TO BE DONE
- Depends On: 1.2, 2.1
- Objective: The Flatpak build has `--filesystem=home`, `--filesystem=/run/media`, `--filesystem=/media` and `--filesystem=/mnt`.
- Steps:
  1. **The maintainer does this step by hand; the agent must not edit the manifest** (Flathub: "manifests must not contain AI-generated or AI-assisted content"). The maintainer adds `- --filesystem=home`, `- --filesystem=/run/media`, `- --filesystem=/media` and `- --filesystem=/mnt` to `finish-args` in `flatpak/io.github.fjrevoredo.mini-diarium.yml`. The agent only runs the validation.
  2. Read `.github/workflows/flathub-publish.yml`; confirm it copies the rewritten manifest with `finish-args` unchanged (`rewrite-manifest.py` has no `finish-args` handling); list the justification points (from the ADR) in `docs/FLATPAK_MAINTENANCE.md` as notes for the maintainer. The maintainer writes the comment on the Flathub PR in their own words (no AI-written text on Flathub); the moderator holds the build until it is approved.
- Validation: `grep -cE -- "--filesystem=(home|/run/media|/media|/mnt)$" flatpak/io.github.fjrevoredo.mini-diarium.yml` prints `4`; inspection of `flathub-publish.yml` shows no `finish-args` edit.
- Notes: Commit: `feat(flatpak): allow journals in the home folder and on mounted drives (#370)`.

#### Task 2.3: Correct the portal refusal and remove the Flatseal help

- Status: TO BE DONE
- Depends On: none
- Objective: A pick outside the granted areas (still a portal path) gets a correct, actionable message.
- Steps:
  1. Update tests first: `src/lib/errors.test.ts`, `src/components/auth/JournalPicker.test.tsx:472-495`, Rust guard tests in `auth_journals.rs`.
  2. Backend string `auth_journals.rs:129` → `"Path is a document portal location"`; regex `src/lib/errors.ts:33` to match it.
  3. `errors.portalPathRejected` (en + 8 locales): the location is outside the home folder and the drive folders (`/run/media`, `/media`, `/mnt`), so the app cannot keep access; move the journal into the home folder (or the default folder shown), or onto a drive mounted in one of those folders, and open it there. No "temporary", no Flatseal.
  4. Remove `auth.picker.portalHelp` / `portalHelpLink` keys and the portal-help block in `JournalPicker.tsx`; keep the default-folder hint if still useful.
  5. Add the granted areas to the Flatpak recovery steps of `JournalUnavailable.tsx` (left out of Task 1.2 on purpose).
- Validation: `bun run test:run`, `cargo test --workspace`, `bun run validate:locales`; `grep -rni "temporar" src/i18n/locales` finds no portal text (exit 1 = pass).
- Notes: Commit: `fix(flatpak): correct the portal-path refusal text (#370)`.

#### Task 2.4: Security review and honest docs

- Status: TO BE DONE
- Depends On: 2.1
- Objective: The threat docs state what the filesystem permissions change.
- Steps:
  1. Load the `security-stance` skill.
  2. Check Rhai file access: with `Engine::new()` the default module resolver may let `import "<path>"` read `.rhai` files. Test with a temporary plugin; record the result in the Decision Log. If import reads files, add a follow-up TODO (do not change plugin behaviour here).
  3. Add to `docs/PRIVACY.md` "Data Storage" (it has no Flatpak section yet) a Flathub paragraph: the app can read and write the home folder and every drive mounted under `/run/media`, `/media` or `/mnt`; it still makes no network connection; what this means for a compromised app or plugin.
- Validation: Inspection of `PRIVACY.md`; DEC entry for the Rhai result exists.
- Notes: Commit: `docs(privacy): describe the Flatpak filesystem permissions (#370)`.

#### Task 2.5: Correct user docs, KI-10, CHANGELOG, TODO-0198

- Status: TO BE DONE
- Depends On: 2.2, 2.3
- Objective: Every doc from commit `3a20013` matches the real behaviour.
- Steps:
  1. `website/docs-src/00-getting-started.md`: Flathub journals can be anywhere under the home folder or on a drive mounted under `/run/media`, `/media` or `/mnt` (USB drives normally are); other locations are refused; how to move a journal.
  2. `docs/KNOWN_ISSUES.md` KI-10: rewrite (cause = portal limits; mitigation = the four filesystem permissions; remaining limits: other mount roots, a drive without label/UUID that mounts at a new path, two installed branches, downgrade before this version).
  3. CHANGELOG `[Unreleased]` (`CHANGELOG.md:40`): replace the Flatseal entry with the permission change (`### Changed`, home folder and mounted drives) and the corrected refusal (`### Fixed`).
  4. `docs/todo/TODO.md` TODO-0198: change the title (the journal list is not lost on update: the issue is the portal refusal); update sub-items (reproduction done, cause documented, Flatseal sub-item corrected); mark done when Milestone 3 passes.
  5. Run `bun run website:build-static` (PowerShell tool).
- Validation: `grep -rni flatseal website/docs-src docs/KNOWN_ISSUES.md CHANGELOG.md src` shows no advice to use Flatseal for journals (review each hit); website build clean.
- Notes: Commit: `docs(flatpak): correct journal-location guidance (#370)`.

### Milestone 3: Flatpak verification, cleanup and final checks

- Status: TO BE DONE
- Purpose: Prove the integrated change in a real Flatpak build and leave a clean tree.
- Exit Criteria: Flatpak smoke test passes; all Pre-flight Checks pass; plan status COMPLETED.

#### Task 3.1: Flatpak build smoke test

- Status: TO BE DONE
- Depends On: 1.2, 2.2, 2.3
- Objective: The built Flatpak behaves as designed.
- Steps:
  1. Obtain user approval before pushing the branch. Ask before installing `flatpak-builder`, `flatpak-builder-tools`, and the SDK refs from the manifest (`org.gnome.Sdk//50` + the extensions listed in `flatpak/io.github.fjrevoredo.mini-diarium.yml`). Generate `flatpak/cargo-sources.json` and `flatpak/node-sources.json`, then build per `docs/FLATPAK_MAINTENANCE.md:255-272`.
  2. One branch only: a local build installs a second branch next to Flathub `stable` 0.8.0, and the portal check then fails. Back up `~/.var/app/io.github.fjrevoredo.mini-diarium`, uninstall `stable` (no `--delete-data`) before the local install, and reinstall it from Flathub after the test.
  3. Smoke-test checklist: Create New under `~/` → real path, `backups/` on host; Open Existing under `~/` → accepted; reboot → opens with no pick; `flatpak info --file-access=/run/media/$USER`, `=/media` and `=/mnt` → `read-write`; with a USB drive (vfat if possible, as in #370): Create New and Open Existing on the drive → real `/run/media/…` (or `/media/…`) path, `backups/` on the drive, unlock works; unplug → "location not reachable" screen; replug → opens with no pick; Open Existing from outside the granted areas (e.g. `/var/tmp` or `/srv`) → new refusal text; rename the journal folder → "location not reachable" screen; delete only the `.db` → "journal file not found" screen with the explicit create button; `flatpak override --user --nofilesystem=home` → unreachable screen, then reset; restart with the active journal's folder renamed → unreachable screen at startup (not the create screen).
  4. Record results here (≤ 3 lines).
- Validation: Every check above matches the expected result.
- Notes: Requires local installs, a reboot, and a physical USB drive.

#### Task 3.2: Cleanup intermediate artifacts

- Status: TO BE DONE
- Depends On: 3.1
- Objective: Only intended changes remain.
- Steps:
  1. Remove temporary Rhai test plugins and scratch files.
  2. Remove temporary note files; keep the ADR.
  3. Leave `docs/newsletter/2026-11-03-v0.8.0-fenmark.md` untouched.
- Validation: `git status --porcelain` shows only intended files.
- Notes: None.

#### Task 3.3: Final verification

- Status: TO BE DONE
- Depends On: 3.2
- Objective: The branch is shippable.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Run the post-task checklist `docs/best-practices/POST_TASK_BEST_PRACTICES.md` and present its summary template.
  3. Close TODO-0198 (Task 1.3 closes TODO-0202).
- Validation: All Pre-flight Checks green.
- Notes: None.

## Project Gates

- Release order: Milestone 1 ships alone, before or together with Task 2.2, never after it (Hard constraint 4).
- Milestone 2 and Task 3.1 start only when the maintainer lifts the hold (DEC-002).
- Approval required before: Flatpak installs, any reboot, any `git commit`/push, any Flathub PR.
- CHANGELOG `[Unreleased]` entries for both TODOs (Tasks 1.3, 2.5).
- `website/docs-src` changes need `website:build-static` in the same task.
- New schema migration: none expected.

## Pre-flight Checks

Run for Milestone 1 on 2026-12-24. Run all of them again for Milestone 2.

- [x] `cargo test --workspace`
- [x] `cargo clippy --workspace`
- [x] `bun run test:run` (PowerShell tool)
- [x] `bun run type-check`
- [x] `bun run lint` (only the 36 pre-existing warnings, counted 2026-12-24)
- [x] `bun run validate:locales`
- [x] `bun run coverage:diff -- --working-tree`
- [x] `bun run test:e2e:local` (clean lane)
- [x] `bun run website:build-static` leaves no unexpected diff

## Decision Log

### DEC-001 — Permission scope: home plus removable-media mount roots

- Date: 2026-11-03
- Task: 2.2
- Decision: `--filesystem=home`, `--filesystem=/run/media`, `--filesystem=/media`, `--filesystem=/mnt` (was `home` only).
- Rationale: the #370 reporter's journal is on a vfat USB drive at `/run/media/<user>/…` (issuecomment-6614861417); `home` alone does not reach it. `/media` and `/mnt` cover Debian/Ubuntu udisks2 mounts and manual mounts. `host` was rejected as too broad for Flathub review.

### DEC-002 — TODO-0202 ships alone, before the Flatpak permissions

- Date: 2026-12-24
- Task: 1.1
- Decision: Milestone 1 ships from master without Milestone 2. Milestone 2 and Task 3.1 are on hold. The new screen does not name the folders that Flatpak permits until Milestone 2 ships.
- Rationale: The maintainer decided on 2026-12-24 to wait for clear guidance from Flathub. Milestone 1 has no dependency on the permissions: every task in it depends only on Milestone 1 tasks. The old same-release rule only protected users from permissions without the new screens, and that order stays.

### DEC-003 — Local-only journals get other steps and no create button

- Date: 2026-12-24
- Task: 1.2
- Decision: For a journal with auto_protected, the screen tells the user to put the file back and not to remove the list entry, and it hides Create a new journal here. Remove from list stays. Both screens and the picker share one removal dialog (RemoveJournalDialog.tsx).
- Rationale: The list entry holds the only key of a local-only journal, so the planned steps (remove, then open again) would make its file impossible to open, and a new journal would replace the key. A direct call to removeJournal would also skip the consent for backups that exist only on this device.

### DEC-004 — Corrections after the external review

- Date: 2026-12-24
- Task: 1.2
- Decision: The backend also refuses to create a journal when the list entry holds a local key, and creates only in a file that it made itself. The file check runs off the event thread, and late replies of it are ignored. Unlock reports an unreachable location. mapTauriError translates the cause of a wrapped error.
- Rationale: A review by Gemini 4 Neon on 2026-12-24 found these gaps. Each finding was checked against the code; the tests failed before the corrections.

## Final Verification

- Pre-flight Checks all green.
- Flatpak smoke test (Task 3.1) all expected results.
- `git diff master --stat` contains only the files named in this plan plus generated website output.

## Approval Gate

Milestone 1 approved by the maintainer on 2026-12-24. Milestone 2 has the scope of DEC-001 and stays on hold (DEC-002).

## Plan Self-Check

2026-11-03, run on the plan-mode copy:

```
E001 error 0: filename 'write-the-plan-with-cached-tiger.md' does not match YYYY-MM-DD-<name>-plan.md
E002 warning 0: plan is in the plan-mode directory, expected docs/plans
1 error(s), 1 warning(s)
```

Both findings are about the file name and location only (plan mode allows only this file). No content check failed.

2026-11-03, re-run on `docs/plans/2026-11-03-flatpak-home-permission-plan.md`:

```
0 error(s), 0 warning(s)
```

2026-11-03, re-run after the DEC-001 scope change (home + `/run/media` + `/media` + `/mnt`):

```
0 error(s), 0 warning(s)
```

2026-12-24, re-run after the split into two independent parts (DEC-002):

```
0 error(s), 0 warning(s)
```

Manual review on 2026-11-03 (claims checked against the code):
- Corrected: the Create New / Open Existing line numbers were reversed (`handleConfirmCreate` is `:197-199`).
- Added: `startup_journal_paths` swaps an unreachable journal for `app_dir` (root cause of the startup screen); `create_diary_auto` needs the same refusal; the E2E seed relies on the create screen; extra test files that mock `journalExists`; the CRAP baseline entry; the exact clippy command; PRIVACY.md has no Flatpak section; `rewrite-manifest.py` has no dry-run mode; the local Flatpak build needs generated sources and only one installed branch.

## Execution Notes

- Edit only this file; any plan-mode copy is superseded.
- First step after approval: re-run `check-plan.py`, then set `Plan Status: APPROVED`.
