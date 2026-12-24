# Safety backups and user backups (TODO-0173)

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
- Template: milestoned
- Tracking: tracked (project convention)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-17 19:57 UTC
- State: All three findings from the second Neon 4 review addressed. Changes uncommitted.
- Green / Red: 1586 frontend, 1103 Rust, 8 Windows desktop specs plus isolated malformed-ID startup passed. Patch coverage 81.8%.
- Next runnable: none
- Live environment: none
- Next IDs: Task 5.7; DEC-017
- Risks: Linux CI complexity comparison pending. No macOS, Linux or MSIX checks. Config writes still non-atomic (TODO-0182).
- Stop: done — Windows desktop checks and local gate passed.

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master` (trunk-based, no feature branches), clean at `e54ea7cc` on 2026-12-16. All line numbers below are from that commit.
- Stack: Tauri 2, Solid 2 (`onSettled`, two-argument `createEffect`), Kobalte, Rust workspace `crates/mini-diarium-crypto` → `crates/mini-diarium-core` → `src-tauri`, SQLite schema v16. This plan changes no schema.
- Exact commands (PowerShell tool, repo root; from Git Bash use `MSYS_NO_PATHCONV=1 cmd.exe /c "..."` for `bun`):
  - Test: `bun run test:run`, `cargo test --workspace`, `bun run test:e2e:local`
  - Lint: `bun run type-check`, `bun run lint`, `cargo clippy --workspace --all-targets -- -D warnings`
  - Build: `cargo build --workspace`, `bun run build`
  - Docs: `bun run website:build-static`, `bun run validate:locales`, `bun run diagrams:check`
- Read before you start: `src-tauri/CLAUDE.md` Gotchas 10-13, `src/CLAUDE.md`, `e2e/CLAUDE.md`, the `security-stance` skill, and TODO-0173-01 in `docs/todo/TODO_EXTRA.md`.

### The problem

Today one folder, `<journal folder>/backups/<file stem>/`, holds all snapshots. Fenmark writes there on unlock and lock (history for the user) and also before a migration, key replacement, restore, reset, import, auth-method removal or move (protection for Fenmark's own risky writes). Users who make their own backups want the automatic history off and a clean folder. That is not safe while both kinds share one folder and one code path.

### Terms

- **User store**: `<journal folder>/backups/<name>/`. Triggers: `Unlock`, `Lock`, `Manual`.
- **Safety store**: `<app data>/safety/<journal key>/`. Triggers: `Migration`, `Destructive(_)`, `PreRestore`, and the pre-v3 migration copy.
- **Legacy safety copy**: a snapshot with a safety trigger that an older version wrote to the user store.
- **App data**: `DiaryState.app_data_dir` (the folder that holds `config.json`; `MINI_DIARIUM_APP_DIR` in E2E).

### Accepted product decisions (maintainer, 2026-12-14, TODO-0173-01)

- Safety copies never depend on a user setting or on the journal location.
- The switch turns off automatic user backups only. Off means no automatic user snapshot and no automatic retention in the user store. "Back up now" still works.
- The switch is a field on `JournalConfig` in `config.json`. Absent means on.
- Safety folder: `<app data>/safety/<journal id>/`, with the ID from `config.json`.
- Failure rules stay: migration, key replacement and restore refuse when their safety copy fails. Reset, import, auth-method removal and move continue.
- Safety retention: keep the newest of each kind, all copies younger than 30 days, and the 5 newest. Then delete the oldest until the total is under max(1 GB, 3 × journal size). Never delete a file in use. If the newest of each kind alone exceed the budget, keep them and warn.
- Legacy safety copies stay where they are. Automatic cleanup does not delete them for 12 months.
- When the switch goes off and the user folder has backups: ask whether to delete them (default: keep) and say how many are safety copies.
- A backup is named by `(journal, store, filename)` in IPC. The panel shows two lists, both restorable.
- "Remove from list" asks whether to delete the journal's safety backups too (default: keep). A safety folder with no registered journal is deleted when its newest file is older than 12 months.
- The split and the switch ship in the same release.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| One folder for all triggers | `BackupContext { db_path, backups_dir, app_version }` | `crates/mini-diarium-core/src/backup/mod.rs:70` |
| Triggers | `Unlock`, `Lock`, `Migration`, `Destructive(name)`, `Manual`, `PreRestore`, `Adopted` | `crates/mini-diarium-core/src/backup/policy.rs` (`SnapshotTrigger`) |
| Retention runs on every `create_snapshot` call, also on skipped ones | doc comment and `apply_retention` | `crates/mini-diarium-core/src/backup/mod.rs:99-109`, `mod.rs:213` |
| User retention is tiered; the newest snapshot is never evicted | `plan_retention` | `crates/mini-diarium-core/src/backup/policy.rs:331` |
| Migration copy goes to the journal's `backups_dir` | `migrate_with_pre_migration_snapshot` | `crates/mini-diarium-core/src/db/schema/open.rs:22` (calls at 86, 103, 201, 252) |
| v1 and v2 migrations write their own copy without a manifest record | `create_pre_v3_snapshot` | `crates/mini-diarium-core/src/backup/mod.rs:391`; `db/schema/migrations/v1_to_v2.rs:13`, `v2_to_v3.rs:26` |
| Restore stages the source first, then takes the `PreRestore` copy | `restore_from_snapshot` | `crates/mini-diarium-core/src/backup/restore.rs:100-125` |
| A failed restore reopens and can migrate again | `roll_back`, `reopen_current` | `crates/mini-diarium-core/src/backup/restore.rs:195`, `restore.rs:329` |
| Stem collision source | `dir.join("backups").join(file_stem)`: `work` and `work.db` give the same folder | `crates/mini-diarium-core/src/config.rs:314-325` |
| The move command computes the stem a second time | own copy of the rule | `src-tauri/src/commands/auth/auth_directory.rs:23-40` |
| `db_path` and `backups_dir` are two separate mutexes | `DiaryState` | `src-tauri/src/commands/auth/mod.rs:11-12`; writes in `auth_journals.rs:314`, `auth_directory.rs:119-123` |
| After the last journal is removed, both paths stay stale | `remove_journal_inner` | `src-tauri/src/commands/auth/auth_journals.rs:314` |
| Snapshot call sites in the app | unlock, lock, exit, reset, import, slot removal, move, rotation, manual, restore | `backup_triggers.rs:157,233,257`; `exit.rs:92`; `auth_core.rs:467`; `plugin.rs:62`; `auth_slots.rs:202`; `auth_directory.rs:159`; `auth_rotate.rs:56`; `backup.rs:96,296` |
| Commands name a backup by file name only | `verify_backup`, `delete_backup`, `restore_backup`, `check_backup_credentials`, `open_backup_readonly` | `src-tauri/src/commands/backup.rs:128,159,262`; `backup_inspect.rs:78,115`; `src/lib/tauri/backup.ts` |
| Journal ID format | 16 lowercase hex characters | `crates/mini-diarium-core/src/config.rs:54-58` |
| Config setters use a lenient load | malformed JSON reads as empty, so a setter can overwrite it; `read_strict_config` exists | `crates/mini-diarium-core/src/config.rs` (`load_config`, `read_strict_config`) |
| No journal ID in some modes | `MINI_DIARIUM_DATA_DIR` bypasses `config.json` | `src-tauri/src/commands/auth/auth_journals.rs:41-73` |
| Longest saved database filename | 233 bytes, so `<filename>.backups` fits in 255 | `crates/mini-diarium-core/src/config.rs:216` |
| The UI tells users to delete old backups after a compromise | "If it was compromised, delete those backups too."; "Older backups … still use the old key. Delete the ones you do not need" | `src/i18n/locales/en.ts:520`, `en.ts:580` |
| Attachment save refuses the backups folder | `ensure_safe_destination` | `src-tauri/src/commands/attachments.rs:88-126` |
| A journal cannot be added from a backups folder | `is_backup_location` | `src-tauri/src/commands/auth/auth_journals.rs:113` |
| Path scrubber knows only the home folder, `/home/`, `/Users/` and drive letters | `path_start_len` | `src-tauri/src/log_capture.rs:236-261` |
| Error texts about the backups folder are matched by the UI | migration and rotation messages | `src/lib/errors.ts:126`; `auth_rotate.rs:47-62`; `open.rs:47` |
| No free-space or UUID crate in the workspace | no match | `grep -rnE "fs2\|fs4\|sysinfo\|uuid" Cargo.toml crates/*/Cargo.toml src-tauri/Cargo.toml` |

### Hard constraints

1. No `git commit` or push without an explicit request. Each `Commit:` step is a proposed message and scope, with no agent attribution. An unrequested commit breaks a standing rule of the maintainer.
2. Keep the lock order `backup_ops → inspection → db`. Another order can deadlock the lock path.
3. Keep verified snapshots, the atomic rename, the staged restore and the live change counter (TODO-0098). Without them a bad copy can replace a good journal, or deduplication stops working.
4. The app crate reaches core only through the façade and never uses `rusqlite`. `cargo test` hides a violation of the `test-support` gate, so also run `cargo build --workspace`.
5. `manifest.json` and log records at `info` and above hold no journal name, title, label or path. These files and records leave the machine in debug dumps.
6. No new network access and no plaintext journal content on disk. These are non-negotiable project rules.
7. Never call `remove_dir_all` on a user store. The folder can contain files that the user put there. Delete only files that `is_snapshot_file_name` accepts, the manifest, and Fenmark's temporary files.
8. No absolute path crosses IPC into a backup command. A path argument would let the WebView read or delete any file.
9. Read E2E environment variables only in `src-tauri/src/lib.rs`. Another place puts a test hook into production code.
10. Comments say what and why now, with no history. Every suppression has a reason.
11. Do not publish a release between Task 2.4 and the end of Milestone 5. In between, safety copies exist that the panel does not show yet.

### Neon 4 review amendments (2026-12-16)

- 1.1–1.2. Require UNC server and share at framing boundaries. Validate generated folder components up to 255 bytes and number repeated case collisions. Repair before selection. Resolve moves before relocation, keep saved names when available and propagate save failures.
- 2.1–2.6. Reserve unregistered and Windows devices, isolate placeholders. Protect inspected files and restore sources, preserve failed evictions in manifests. Use the safety budget in health. Sanitize disk-full errors before generic matching. Guard even absent safety roots and omit migration paths from logs.
- 3.1–3.3. Count files when disabling and retain metadata on partial deletion. Serialize removal, check live encoded keys after migration, skip ambiguous, linked or snapshot-less folders.
- 4.1–4.5. Propagate per-store read errors. Bind inspection to journal and store, close matching handles before deletion. Only user files move. Show off instead of pending, retain read errors, identify pre-restore safety copies and keep removal warnings path-free. Test full IDs separately from diagnostic prefixes.
- 5.1. Select a registered journal in E2E, restore the switch after testing and exercise whole-journal restore separately from entry recovery.

## Goal

Fenmark keeps its safety copies in an internal folder that no setting and no journal location can switch off. The user can turn automatic backups off for each journal and gets a folder that Fenmark does not write to by itself. Both kinds stay visible and restorable.

## Scope

- Two stores with fixed routing, separate manifests, separate health and separate retention.
- The per-journal switch, the offer to delete old files, and the neutral "off" state.
- Two lists in the Backups panel and on the lock screen.
- Safety-folder lifecycle: move, remove from list, orphan cleanup.
- Two existing defects: the shared folder for `work` and `work.db`, and the debug-dump path scrubber.
- User docs, security docs, an ADR, 10 locales.

## Non-Goals

- A user-chosen backup folder, a copy worker, a reduced manifest, or recovery from a file (TODO-0174).
- Changed order in a failed move (TODO-0176), the Flatpak "Open folder" problem (TODO-0177), verification before the final rename (TODO-0178), undo after delete (TODO-0175).
- Mandatory snapshots for reset, import, slot removal and move. They stay best effort.
- Moving, copying or sorting existing backup files.
- A change to how `config.json` is written. Today it is a plain `fs::write`; see Project Gates.

## Assumptions

- `work` and `work.db` in one folder is rare. Nobody reported it, so the fix may leave old mixed files in place. Not measured, because the app has no telemetry.
- The app data folder is on a local, writable drive. If it is not, `config.json` fails too, so the journal list does not work either.
- Older app versions ignore the new `config.json` fields and drop them on the next save. Serde skips unknown fields, as `JournalConfig` has no `deny_unknown_fields` (`config.rs:7`). After a downgrade the switch reads as on, which is the safe side.

## Open Questions

None. The product decisions were accepted on 2026-12-14. The design points that were still open are settled in DEC-001 to DEC-012. The approval of this plan also accepts them; DEC-003, DEC-005 and DEC-008 are visible to users.

## Milestones

### Milestone 1: Independent fixes

- Status: COMPLETED
- Purpose: Remove the two existing defects before the split builds on the same code.
- Exit Criteria: Each journal has its own user folder, the scrubber covers all path shapes, and `cargo test --workspace` passes.

#### Task 1.1: Extend the path scrubber

- Status: COMPLETED
- Depends On: none
- Objective: No absolute path shape that Fenmark can meet reaches the debug dump.
- Steps:
  1. In `src-tauri/src/log_capture.rs` (`path_start_len`, line 236) add `\\server\share`, `//server/share`, `\\?\` (also the `UNC` form), `/Volumes/`, `/mnt/`, `/media/`, `/run/media/`, `/run/user/` and `/run/flatpak/doc/`.
  2. Match only at a token boundary. `https://example.com/mnt/x` stays unchanged. A second pass changes nothing.
  3. Add tests `test_redact_unc_paths`, `test_redact_mounted_volume_paths`, `test_redact_portal_paths`, `test_redact_keeps_urls` and `test_redact_is_idempotent`.
  4. Extend `test_build_debug_dump_leaks_nothing_sensitive` (`debug.rs:561`) with a captured record that has a UNC path.
  5. Commit: `fix: scrub network, volume and portal paths from the debug dump`.
- Validation: The UNC, volume and portal tests fail before step 1 and pass after. `cargo test --manifest-path src-tauri/Cargo.toml log_capture` passes.
- Notes: Paths that contain spaces follow the existing rule for drive-letter paths.

#### Task 1.2: Give each journal its own user backups folder

- Status: COMPLETED
- Depends On: none
- Objective: Two registered journals never share a user backups folder, and no existing file moves.
- Steps:
  1. Add `backups_folder: Option<String>` to `JournalConfig` (`config.rs:7`), skipped when absent. Absent means the file stem, as today.
  2. Add a core function that resolves the folder name: the saved name if present, else the stem. Validate a saved name as one safe path component with the existing filename rules. Refuse an invalid name; never rewrite it.
  3. Add a pure core function that assigns names (DEC-001). Compare folder names without case. The first registered journal keeps the stem. A later one in the same journal folder gets `<full filename>.backups`.
  4. Call the assignment in `add_journal_inner`, in the move (`auth_directory.rs`, for the target folder) and once at startup for pairs that collide already. Write `config.json` only when something changed, and only if the strict read succeeds.
  5. In `add_journal_inner`, use `<full filename>.backups` again when that folder exists already. A re-added journal then finds its old files.
  6. Replace the second stem computation in `auth_directory.rs:23-40` with the core function.
  7. Add tests `test_work_and_work_db_get_separate_backup_folders`, `test_backup_folder_collision_ignores_case`, `test_existing_collision_is_repaired_once`, `test_readded_journal_finds_its_backups_folder`, `test_invalid_saved_backups_folder_is_refused`, and in `auth_directory.rs` `test_move_into_folder_with_same_stem_gets_own_backups_folder`.
  8. Commit: `fix: keep the backups of journals with the same name stem apart`.
- Validation: The first and the last test fail before the change and pass after. `cargo test --workspace` passes.
- Notes: After the repair, old files of the second journal stay in the shared folder. The panel of the first journal shows them. State this in the CHANGELOG.

### Milestone 2: Split the stores in the backend

- Status: COMPLETED
- Purpose: Route each snapshot by purpose and make a wrong route an error.
- Exit Criteria: With the user folder missing or blocked, migration, key replacement and restore still succeed, and each store's retention leaves the other store untouched.

#### Task 2.1: Add store types and the safety path in core

- Status: COMPLETED
- Depends On: 1.2
- Objective: Core knows two kinds of store. A snapshot with the wrong trigger for a store is refused.
- Steps:
  1. Add `StoreKind { User, Safety }` (serde `snake_case`) and `SnapshotTrigger::store()`. The match is exhaustive, so a new trigger forces a decision. `Adopted` is never created by `create_snapshot` and has no target store.
  2. Add newtypes `UserBackupsDir` and `SafetyBackupsDir`. Replace the public fields of `BackupContext` with the constructors `BackupContext::user(..)` and `BackupContext::safety(..)`. The context carries its `StoreKind` and, for the user store, whether retention runs.
  3. `create_snapshot` returns an error before any write when `trigger.store()` differs from the store of the context.
  4. Add `safety_backups_dir(app_data_dir, journal_key)` and `journal_key(id: Option<&str>)` (DEC-002). An ID of 1 to 64 characters from `[0-9a-z]` is used as it is. Any other ID becomes `x-<hex>`; refuse it if the result is longer than 200 bytes. No ID gives `unregistered`.
  5. Until Tasks 2.4 and 2.5, existing callers need the old behaviour. Give them a crate-visible transition constructor that skips the check, and delete it in Task 2.5.
  6. Add tests `test_trigger_routes_to_its_store`, `test_create_snapshot_refuses_wrong_store`, `test_journal_key_is_a_safe_path_component` (cases: `..`, `a/b`, `CON`, upper case, empty) and `test_missing_journal_id_uses_unregistered_key`.
  7. Commit: `refactor: give backup stores a type`.
- Validation: `cargo test --workspace` passes. `grep -rn "backups_dir: &Path" crates/mini-diarium-core/src/backup/mod.rs` shows only functions that work on either store.
- Notes: The name `CON` contains upper case letters, so it becomes hex. Check lower-case `con` too: treat Windows device names as "any other ID".

#### Task 2.2: Add safety retention and protect legacy safety copies

- Status: COMPLETED
- Depends On: 2.1
- Objective: Each store has its own pure retention rule.
- Steps:
  1. Add the pure function `plan_safety_retention(snapshots, budget, protected, now)` in `policy.rs`. Constants: 30 days, 5 newest, 1 GiB floor, 3 × journal size.
  2. A kind is `Migration`, `PreRestore`, `Adopted`, or one `Destructive` operation name. The newest of each kind and all names in `protected` are never evicted.
  3. Over the budget, evict the oldest unprotected copy first, also when it is younger than 30 days. If the protected set alone is over the budget, keep it and set `budget_exceeded`.
  4. In `plan_retention`, take snapshots with a safety trigger out of the input when they are younger than 12 months, counted from `created_at` (DEC-004). They use no tier and no budget. Older ones follow the normal rules.
  5. Choose the function by `StoreKind` in `apply_retention` (`backup/mod.rs:213`). Skip user retention when the context says so.
  6. Add tests `test_safety_retention_keeps_newest_of_each_kind`, `test_safety_retention_keeps_last_30_days_within_budget`, `test_safety_retention_budget_evicts_oldest_first`, `test_safety_retention_warns_when_protected_set_exceeds_budget`, `test_safety_retention_never_evicts_protected_file`, `test_user_retention_ignores_recent_legacy_safety_copies` and `test_user_retention_thins_legacy_safety_copies_after_12_months`.
  7. Commit: `feat: add retention rules for safety backups`.
- Validation: `cargo test --manifest-path crates/mini-diarium-core/Cargo.toml backup` passes.
- Notes: Keep both functions free of I/O and of the clock, as `policy.rs` requires.

#### Task 2.3: Publish the journal paths as one value

- Status: COMPLETED
- Depends On: 2.1
- Objective: A command never sees the database of one journal with the stores of another.
- Steps:
  1. In `commands/auth/mod.rs` add `JournalPaths { journal_id, journal_key, db_path, user_backups, safety_backups }`. Replace the two mutexes at lines 11-12 with one `Mutex<JournalPaths>`.
  2. Add `DiaryState::paths()` (clones the value) and one setter. Map a poisoned mutex to `"Journal state lock failed"`, never `.unwrap()`.
  3. Build the value in one function from `app_data_dir` and the journal config. Use it in startup (`auth_journals.rs:41-73`, `lib.rs:130-161`), switch, removal and move.
  4. When the last journal is removed, publish the placeholder paths (`placeholder_paths`, `auth/mod.rs:62-68`).
  5. Update `make_state` and the other test helpers. Use temp folders where the app data folder differs from the journal folder, so a wrong route is visible.
  6. Add tests `test_switch_publishes_all_paths_together`, `test_remove_last_journal_clears_paths` and `test_startup_without_config_uses_unregistered_key`.
  7. Commit: `refactor: publish the journal paths as one value`.
- Validation: `grep -rnE "state\.(db_path|backups_dir)\.lock" src-tauri/src` finds nothing (exit code 1 is a pass). `cargo test --workspace` passes.
- Notes: `DiaryState::new` and `backups_dir` have many call sites, most in tests. This task changes no behaviour except step 4.

#### Task 2.4: Send migration and restore copies to the safety store

- Status: COMPLETED
- Depends On: 2.2, 2.3
- Objective: A migration or a restore depends on the safety store only.
- Steps:
  1. `open_database`, `open_database_with_keypair`, `open_database_auto`, `migrate_with_pre_migration_snapshot`, `migrate_v1_to_v2` and `migrate_v2_to_v3` take `&SafetyBackupsDir` in place of `backups_dir`.
  2. `create_pre_v3_snapshot` writes to the safety store.
  3. `restore_from_snapshot` takes the source folder (either store) and the safety folder as separate arguments. The `PreRestore` copy, `roll_back` and `reopen_current` use the safety folder. Pass the source name as `protected` when the source is in the safety store.
  4. Pass the new paths from `auth_core.rs` (unlock, create, auto unlock) and `backup.rs`.
  5. Change the error texts: the safety copy is in the app data folder, not in the backups folder. Keep a stable phrase for `src/lib/errors.ts`. Update the mapping and its test in the same commit.
  6. Detect a full disk (`rusqlite::ErrorCode::DiskFull` and the operating-system error) in core and return one fixed text for it. Add the mapping (DEC-006).
  7. Add tests `test_migration_succeeds_when_user_folder_is_blocked`, `test_migration_refused_when_safety_store_fails`, `test_migration_copy_is_written_before_first_migration`, `test_pre_v3_copy_goes_to_safety_store`, `test_restore_from_user_store_writes_safety_copy_to_safety_store`, `test_restore_from_safety_store_keeps_its_source` and `test_failed_restore_rolls_back_with_blocked_user_folder`.
  8. Commit: `feat: keep migration and restore copies in the app data folder`.
- Validation: The two tests with a blocked user folder fail before step 1 and pass after. `cargo test --workspace` and `bun run test:run` pass.
- Notes: Block a folder in a test by putting a file in its place. This works on all platforms without permission changes.

#### Task 2.5: Send the other safety copies to the safety store

- Status: COMPLETED
- Depends On: 2.4
- Objective: All safety triggers use the safety store. The user store gets `Unlock`, `Lock` and `Manual` only.
- Steps:
  1. Route `snapshot_before_destructive` (`backup_triggers.rs:257`) and `take_rotation_snapshot` (`auth_rotate.rs:47-62`) to the safety store.
  2. Keep unlock, lock, exit and manual snapshots in the user store.
  3. Delete the transition constructor from Task 2.1.
  4. The move relocates the user store only. The safety copy for the move and the safety folder stay in place.
  5. Add tests `test_each_destructive_command_writes_only_to_safety_store`, `test_rotation_refused_when_safety_store_fails`, `test_rotation_succeeds_when_user_folder_is_blocked`, `test_unlock_and_lock_write_only_to_user_store` and `test_move_leaves_safety_store_in_place`.
  6. Commit: `feat: keep all safety copies in the app data folder`.
- Validation: `cargo test --workspace` and `cargo build --workspace` pass. No caller of the transition constructor remains.
- Notes: Deduplication and the one-per-hour rule now compare with user snapshots only. A safety copy does not delay the next user backup.

#### Task 2.6: Protect the safety folder

- Status: COMPLETED
- Depends On: 2.3
- Objective: No other feature writes into the safety folder or opens a journal from it.
- Steps:
  1. `is_backup_location` and `check_journal_location` refuse any location in `<app data>/safety/`.
  2. `ensure_safe_destination` (`attachments.rs:88`) refuses the full safety root, not only the folder of the active journal.
  3. Create the safety folders with the same permissions as the user backups folder.
  4. `backup_health` checks the app data folder as the parent of a safety store that does not exist yet. The journal folder is the wrong parent for it.
  5. Add tests `test_add_journal_refuses_safety_folder`, `test_attachment_save_refuses_safety_root` and `test_safety_health_ignores_missing_journal_folder`.
  6. Commit: `feat: guard the safety backups folder`.
- Validation: `cargo test --workspace` passes.
- Notes: Compare canonical paths, as the existing attachment guard does.

### Milestone 3: Switch and folder lifecycle in the backend

- Status: COMPLETED
- Purpose: Add the switch and define what happens to files when a journal or the switch changes.
- Exit Criteria: With the switch off, unlock, lock and exit leave the user folder byte-for-byte unchanged, and all safety copies still appear.

#### Task 3.1: Store the switch and apply it to the triggers

- Status: COMPLETED
- Depends On: 2.5
- Objective: The switch stops automatic user snapshots and automatic user retention, and nothing else.
- Steps:
  1. Add `user_backups_enabled: Option<bool>` to `JournalConfig` and a `bool` to `JournalInfo`. Absent means on.
  2. Add a core setter with a strict config read. It fails on malformed JSON and on an unknown journal ID.
  3. Add the command `set_user_backups_enabled(journal_id, enabled)`. It needs an unlocked journal with the same ID. Take `backup_ops` first, so a running snapshot ends before the command returns. Register it in `commands/mod.rs` and `lib.rs`.
  4. `snapshot_after_unlock` and `take_connection_and_snapshot` read the switch at the time of use. An unreadable config or a missing journal means on.
  5. With the switch off, the lock path still moves the connection, closes it and fires the completion signal. It skips only the snapshot.
  6. `create_backup_now` always writes. With the switch off it runs no retention.
  7. Add tests `test_switch_off_unlock_lock_leave_user_folder_unchanged` (compare names, sizes and hashes), `test_switch_off_exit_writes_no_user_backup`, `test_switch_off_manual_backup_writes_without_retention`, `test_switch_off_keeps_safety_copies`, `test_switch_setter_refuses_malformed_config`, `test_switch_setter_refuses_unknown_journal` and `test_unreadable_switch_means_on`.
  8. Commit: `feat: add a switch for automatic backups`.
- Validation: `cargo test --workspace` passes.
- Notes: Log only the fact that the setting changed, with no journal name.

#### Task 3.2: Delete the user backups on request

- Status: COMPLETED
- Depends On: 3.1
- Objective: The user can empty the user store without a risk for other files.
- Steps:
  1. Add a core function that counts the snapshots in the user store: total, with a safety trigger, and `Adopted` (reason unknown).
  2. Add a core function that deletes the files that hard constraint 7 allows, then removes the folder only if it is empty. It returns the number of deleted files and of failures.
  3. Add the command `delete_user_backups(journal_id)`. It needs an unlocked journal with the same ID, takes `backup_ops`, and closes an open inspection of a user-store file first.
  4. Run it through `run_blocking`.
  5. Add tests `test_delete_user_backups_keeps_foreign_files`, `test_delete_user_backups_never_touches_safety_store`, `test_delete_user_backups_reports_locked_file` and `test_delete_user_backups_closes_inspection`.
  6. Commit: `feat: delete the user backups of a journal on request`.
- Validation: `cargo test --workspace` passes.
- Notes: The command takes no path and no file list.

#### Task 3.3: Handle the safety folder when a journal is removed

- Status: COMPLETED
- Depends On: 2.5
- Objective: A removed journal keeps its safety copies by default, and forgotten folders do not stay forever.
- Steps:
  1. `remove_journal(id, delete_safety_backups)`: remove the config entry first. Then delete the safety folder if the flag is set. A failed delete is a warning in the result, not an error.
  2. Delete only a folder that is a direct child of the safety root and belongs to that ID.
  3. Add a startup cleanup on a background thread. It deletes an orphan safety folder when its newest snapshot is older than 12 months.
  4. Run the cleanup only when the strict config read succeeds and the list has at least one journal. Skip `unregistered`, files, symlinks and junctions.
  5. Add tests `test_remove_journal_keeps_safety_copies_by_default`, `test_remove_journal_deletes_only_its_safety_folder`, `test_orphan_cleanup_waits_12_months`, `test_orphan_cleanup_skips_malformed_config` and `test_orphan_cleanup_skips_links`.
  6. Commit: `feat: clean up safety backups of removed journals`.
- Validation: `test_orphan_cleanup_skips_malformed_config` fails when the strict read is replaced by the lenient one, and passes after. `cargo test --workspace` passes.
- Notes: A malformed `config.json` reads as an empty list in the lenient loader. Without step 4, every safety folder looks like an orphan.

### Milestone 4: IPC and user interface

- Status: COMPLETED
- Purpose: Show both stores and give the user the switch.
- Exit Criteria: Both lists work in Preferences, in the overlay and on the lock screen, also when one store cannot be read. All 10 locales are complete.

#### Task 4.1: Name a backup by journal, store and file in IPC

- Status: COMPLETED
- Depends On: 2.5, 3.1
- Objective: Equal file names in two stores, or a journal switch during a request, never hit the wrong file.
- Steps:
  1. Add `BackupRef { journal_key, store, file_name }`. Use it in verify, delete, restore, credential check and open. Delete the second `journal_paths` in `backup_inspect.rs:60` and resolve the reference in one shared function.
  2. That function compares `journal_key` with the active paths and checks `is_snapshot_file_name`. On a mismatch return the fixed text "Journal selection changed" and map it in `errors.ts`.
  3. The overview returns the journal key, the switch state, and for each store its list, its health and its own error. An error in one store does not hide the other.
  4. `RestoreSummary` names the safety copy with its store. `InspectedSnapshot` holds the store.
  5. `reveal_backups_folder(store)` opens the real folder, as `reveal_target` does today.
  6. Change `src/lib/tauri/backup.ts` and its callers in the same commit. Keep one list in the panel in this step (user store first, then safety store), so the app stays usable.
  7. Add tests `test_same_file_name_in_both_stores_resolves_by_store`, `test_backup_ref_of_other_journal_is_refused`, `test_backup_ref_refuses_path_in_file_name` and `test_overview_survives_one_unreadable_store`.
  8. Commit: `feat: address backups by journal, store and file name`.
- Validation: `cargo test --workspace`, `bun run test:run` and `bun run type-check` pass.
- Notes: The lock-screen overview stays metadata only and opens no database.

#### Task 4.2: Show two lists in the Backups panel

- Status: COMPLETED
- Depends On: 4.1
- Objective: The user sees "Your backups" and "Safety backups" with their own state and actions.
- Steps:
  1. Split the list part of `BackupsPanel.tsx` (577 lines) into a section component that takes the store. Use it twice.
  2. Each section has its health line, empty text, error text and "Open folder" button. The safety section explains its purpose in one sentence.
  3. Key the busy state by store and file name. Drop a reply when the journal key or `loadGeneration` changed.
  4. Both sections offer restore, restore entries, verify and delete. The delete question for a safety copy says that it protects an update or a restore (DEC-005).
  5. With the switch off, the user section shows the neutral line "Automatic backups are off". It shows no warning about an old last backup. A real read error still shows.
  6. In the reduced lock-screen mode, show both sections with the actions that this mode has today.
  7. Add `data-testid` values `backups-section-user` and `backups-section-safety`. Keep the current test IDs inside the sections. Update the table in `src/CLAUDE.md`.
  8. Add tests in `BackupsPanel.test.tsx`: same file name in both lists acts on the correct store; one failed store leaves the other usable; the off state is neutral; a late reply after a journal switch is ignored; the lock-screen mode shows both lists.
  9. Add the texts to `en.ts` and the 9 JSON locales.
  10. Commit: `feat: show user backups and safety backups apart`.
- Validation: `bun run test:run`, `bun run type-check`, `bun run lint` and `bun run validate:locales` pass.
- Notes: Locale files are in `src/i18n/locales/`. Use the key group `prefs.backups.*`.

#### Task 4.3: Add the switch and the delete question

- Status: COMPLETED
- Depends On: 3.2, 4.2
- Objective: The user can turn automatic backups off and can choose a clean folder.
- Steps:
  1. Add the switch at the top of `PreferencesBackupsTab.tsx`: "Automatic backups when I unlock, lock or close this journal". Under it: "Safety backups that protect updates and restores always stay on." Use `data-testid="backups-auto-toggle"`. Show it only when a registered journal is unlocked.
  2. Save at once. On an error, show the stored value again and a message through `mapTauriError`.
  3. After a successful switch to off, if the user store has files, open an in-app dialog. It gives the total, the number of safety copies and, if not zero, the number of older files with an unknown reason. "Keep" has the focus and is the result of Escape.
  4. "Delete" calls `delete_user_backups` and reports failures. Then reload the overview.
  5. The text says that with automatic backups off, Fenmark keeps no history of changes.
  6. Add tests in `PreferencesBackupsTab.test.tsx`: a failed save shows the stored value; off with an empty folder asks nothing; Escape keeps the files; delete runs only after the explicit choice; the counts are correct; the switch is absent when locked.
  7. Add the texts to all 10 locales.
  8. Commit: `feat: let the user turn automatic backups off`.
- Validation: `bun run test:run`, `bun run type-check`, `bun run lint` and `bun run validate:locales` pass.
- Notes: The switch is off before the question appears. Keeping the files is a complete result.

#### Task 4.4: Ask about safety backups when a journal is removed

- Status: COMPLETED
- Depends On: 3.3, 4.1
- Objective: "Remove from list" offers to delete the safety backups, and keeps them by default.
- Steps:
  1. Replace the native question in `JournalPicker.tsx:55` with an in-app dialog. It has the current text and an unchecked box "Also delete this journal's safety backups". The journal file and the user backups stay.
  2. Pass the flag through `src/state/journals.ts` and `src/lib/tauri/journals.ts`. Show the warning of a failed delete.
  3. Add tests in `JournalPicker.test.tsx`: the default sends `false`; a checked box sends `true`; cancel sends nothing; the box resets for the next journal.
  4. Add the texts to all 10 locales.
  5. Commit: `feat: offer to delete safety backups with a removed journal`.
- Validation: `bun run test:run` and `bun run validate:locales` pass.
- Notes: Check the E2E specs that remove a journal. A native dialog mock there no longer applies.

#### Task 4.5: Report both stores in the debug dump

- Status: COMPLETED
- Depends On: 4.1
- Objective: A debug dump shows the state of both stores without private data.
- Steps:
  1. In `debug.rs` (`read_backup_stats`, line 383) report count, size, health and retention rule for each store, and the switch state.
  2. Do not add the journal key, a folder name or a path.
  3. Extend `test_build_debug_dump_leaks_nothing_sensitive` with a journal ID and a `.backups` folder name, and add `test_debug_dump_reports_both_stores`.
  4. Commit: `feat: report both backup stores in the debug dump`.
- Validation: `cargo test --manifest-path src-tauri/Cargo.toml debug` passes.
- Notes: The field names can change. `grep -rn "backup_count" src scripts website/docs-src` finds no reader.

### Milestone 5: Docs, full checks and cleanup

- Status: COMPLETED
- Purpose: Document the change, test it in the real app and make the repository ready to ship.
- Exit Criteria: Docs match the behaviour, the `## Pre-flight Checks` list passes, TODO-0173 is closed and the plan status is COMPLETED.

#### Task 5.1: Cover the flow in E2E

- Status: COMPLETED
- Depends On: 4.2, 4.3, 4.4
- Objective: The real binary proves the routing and the switch.
- Steps:
  1. Update `e2e/specs/backup-restore.spec.ts` for the sections. After a restore from the user list, the safety list has a new copy.
  2. Add `e2e/specs/backup-switch.spec.ts`: turn the switch off, keep the files, edit, lock and unlock; the user list is unchanged and "Back up now" adds one item.
  3. If `MINI_DIARIUM_DATA_DIR` gives no registered journal, the switch is absent. Then register a journal in the spec with the normal UI, or set the state up as `e2e/CLAUDE.md` describes for the stateful mode. Do not read an environment variable outside `lib.rs`.
  4. Commit: `test: cover safety backups and the backup switch in E2E`.
- Validation: `bun run test:e2e:local` passes. A second run of both specs on the same journal passes too.
- Notes: TODO-0180 describes two known races in this suite. Compare a failure with that item before you change product code.

#### Task 5.2: Update the user and security docs

- Status: COMPLETED
- Depends On: 4.5
- Objective: Users find both kinds, their folders and their limits.
- Steps:
  1. Rewrite `website/docs-src/09-backups.md` around the two kinds: when each is made, where it is on each platform, how long it stays, the switch, deletion, removal from the list, and where copies from older versions are.
  2. State the limits: safety copies are on the same device, they are not a replacement for an own backup, and a removed and re-added journal starts with an empty safety list.
  3. Check the backup text in `website/docs-src/01-*`, `05-*`, `07-*` and `10-*`, `docs/USER_GUIDE.md` and `docs/KNOWN_ISSUES.md`.
  4. Update `SECURITY.md` (storage locations; safety copies open with the credentials of their time; delete them after a compromise).
  5. Run `bun run website:build-static`.
  6. Commit: `docs: explain user backups and safety backups`.
- Validation: `bun run website:build-static` changes no file on a second run, except the dates in `website/sitemap.xml`. `grep -rn "backups/" website/docs-src SECURITY.md` shows no claim that all copies are in the journal folder.
- Notes: No private correspondence and no data about the person who asked for this feature.

#### Task 5.3: Update the developer docs

- Status: COMPLETED
- Depends On: 4.5
- Objective: The next developer knows the rule and where it is enforced.
- Steps:
  1. Add `docs/decisions/2026-12-safety-backup-store.md`: the principle, the two stores, the journal key, the retention and the rejected options (UUID in the journal, one shared folder). Link it in the root `CLAUDE.md`.
  2. Add both new fields to the `JournalConfig` table in `docs/decisions/2026-05-settings-storage-taxonomy.md` with the reason for `config.json`.
  3. Update Gotcha 11 and the state description in `src-tauri/CLAUDE.md`, the backup and config sections in `crates/mini-diarium-core/API.md`, and the backup row of the `security-stance` skill in `.agents/skills/`.
  4. Update `docs/diagrams/unlock.mmd` if it shows the backup folder, then run `bun run diagrams`.
  5. Commit: `docs: record the safety backup store decision`.
- Validation: `bun run diagrams:check` passes.
- Notes: Never edit `.claude/skills/`; it is a generated mirror.

#### Task 5.4: Check the change in the real window

- Status: COMPLETED
- Depends On: 5.1
- Objective: The flows work in the real Windows app with a journal from the last release.
- Steps:
  1. Use the `tauri-agent-dev` skill with a scratch app data folder. Never use the real journals of the maintainer.
  2. Start with a journal and backups that the last release made. Check that old files stay and both lists are correct.
  3. Replace the user backups folder with a file. Check that key replacement and restore work and that the user section shows a problem.
  4. Turn the switch off, keep the files, close and open the app. Check that the user folder is unchanged.
  5. Check both "Open folder" buttons, the lock-screen view, the delete dialog and the removal dialog with the keyboard.
  6. Write the results in Notes.
- Validation: Each step gives the described result. A difference is a new task or a fix, not a remark.
- Notes: See DEC-014 and DEC-015 for Windows results. macOS, Linux and MSIX were not checked.

#### Task 5.5: Clean up and close the TODO

- Status: COMPLETED
- Depends On: 5.2, 5.3, 5.4
- Objective: Only intended changes remain, and the records are complete.
- Steps:
  1. Remove scratch folders, debug output and temporary fixtures. Check that no transition code from Task 2.1 remains.
  2. Add CHANGELOG entries: Added (switch, safety store, two lists), Fixed (shared folder for equal stems with its limit for old files, path scrubber), and Changed (location of new safety copies).
  3. Close TODO-0173 with the `todo-manager` skill.
  4. Commit: `docs: add the changelog entry and close TODO-0173`.
- Validation: `git status --porcelain` lists only intended files.
- Notes: Do not remove user files or unrelated changes.

#### Task 5.6: Final verification

- Status: COMPLETED
- Depends On: 5.5
- Objective: The complete change passes after the cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Do the inspections in `## Final Verification`.
  3. Fix failures and run again, or record the blocker.
- Validation: All items pass.
- Notes: None

## Project Gates

- The maintainer approves this plan before the implementation starts.
- The maintainer asks for each commit and push. Without a request, give only the proposed message.
- Hard constraint 11: no release from a state between Task 2.4 and the end of Milestone 5.
- Stop and ask if a test shows that a user file or a snapshot is deleted outside the described rules.
- `config.json` is written without an atomic rename, and it can hold the device key of a local-only journal. This plan adds few writes to it and does not fix this. Suggest a separate TODO at handover.
- Report with the summary template in `docs/best-practices/POST_TASK_BEST_PRACTICES.md`.

## Pre-flight Checks

- [x] `bun run pre-commit`
- [x] `cargo test --workspace`
- [x] `cargo build --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `bun run validate:locales`
- [x] `bun run build`
- [x] `bun run test:e2e:local`
- [x] `bun run diagrams:check`
- [x] `bun run website:build-static` changes no file on a second run, except the dates in `website/sitemap.xml`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

The design decisions of the planning phase are in
[the companion decisions file](2026-12-16-safety-backups-and-user-backups-decisions.md) (DEC-001 to DEC-012).
Entries of the implementation start at DEC-013 and go below.

### DEC-013 — Windows test startup (2026-12-17)

Both the restore and daily headings specs hit the startup race in TODO-0180. WebView2 already starts on the packaged app URL. Let it finish instead of navigating to the custom scheme a second time. Keep the existing navigation on other platforms. Both specs passed on the next run. The switch spec also restores its latest manual backup and checks the safety list.

### DEC-014 — Window checks (2026-12-17)

Use only disposable journals. The Windows sandbox covered both lists when locked, keyboard focus on Keep, Escape, lock and unlock while off, manual creation, restore from both stores, and a safety restore with a file blocking the user folder. For a second Windows check, build a fixture with the tagged v0.10.0 core and run the packaged app on a hidden desktop. The old user snapshot stayed byte-identical, the safety list started empty, and all user-folder hashes stayed unchanged after disabling automatic backups, locking and restarting. Enter kept the files, the removal checkbox started clear and Escape cancelled removal. With a file blocking the user folder, key rotation succeeded, the user section reported an error and one safety copy appeared. Both Open folder buttons accepted Enter without an app error. Explorer selection was not visually inspected.

### DEC-015 — Keep keyboard focus during the switch (2026-12-17)

In the packaged app, disabling the checkbox during the save moved focus to the document body. The parent Preferences dialog then scheduled a focus change and took focus from Keep. Use aria-disabled with an input guard while the operation runs. Make the desktop test assert focus and press Enter before continuing.

### DEC-016 — Implementation review corrections (2026-12-17)

Compare orphan keys without ASCII case distinctions, recheck the active set before deletion and continue after an individual cleanup failure. On Windows, bulk deletion still refuses all reparse points, including some cloud placeholders. This limitation is documented to avoid following links during deletion. Keep caller pins and the safety source through pre-restore retention and subsequent migration. The production database-open API requires a safety directory. Fixture builds retain raw-path conversions.

Journal changes publish only after persistence. Omit IDs from rename logs and paths from migration recovery errors. The review identified full paths in returned errors, not in the direct migration error log. Bulk deletion runs off the command thread, returns counts and refreshes the panel on partial failure. Guard pending replies by journal and panel lifetime.

## Final Verification

- `grep -rnE "BackupContext::(user|safety)" src-tauri/src crates/mini-diarium-core/src` lists every snapshot call site, and each one matches the store of its trigger.
- `grep -rn "remove_dir_all" crates/mini-diarium-core/src/backup src-tauri/src/commands` shows no call on a user store except the existing end of `relocate_backups`.
- `grep -rn "rusqlite" src-tauri/src` finds nothing (exit code 1 is a pass).
- The results of Task 5.4 are recorded.

The Windows suite passed all eight specs after rebuilding with the keyboard fix. The backup specs passed on repeated runs against one persistent journal. The second static website build produced an identical diff. Inspection confirmed creation routes for both stores, no new recursive removal of user directories, and no direct rusqlite imports in the app. No commit or push was requested.

## Approval Gate

Approved by the maintainer on 2026-12-16, with a Neon 4 review required before implementation.

## Plan Self-Check

```
$ python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-16-safety-backups-and-user-backups-plan.md --strict
0 error(s), 0 warning(s)
```

Run: 2026-12-17

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan> resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
