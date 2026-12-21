# User backup folder and journal recovery

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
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

- Updated: 2026-12-21 23:57 UTC
- State: All tasks completed; changes not committed
- Green / Red: all checks pass; CRAP on Windows reports known drift (DEC-032)
- Next runnable: none
- Live environment: none
- Next IDs: Task 6.5; DEC-036
- Risks: none
- Stop: done — implementation complete, commit waits for the maintainer

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, clean at `594121cd`. Trunk-based: no feature branch.
- Product: Fenmark (crates and binary keep the name `mini-diarium`). Encrypted, local-first journal.
- Stack: Tauri v2, SolidJS, Rust workspace (`mini-diarium-crypto` -> `mini-diarium-core` -> `src-tauri`), SQLite schema v16.
- Origin: TODO-0174 (`docs/todo/TODO.md:40`), accepted decisions TODO-0174-01 (`docs/todo/TODO_EXTRA.md:737`). Its dependency TODO-0173 is complete.
- Exact commands (repo root; `bun` through the PowerShell tool or `MSYS_NO_PATHCONV=1 cmd.exe /c "..."`):
  - Test: `cargo test --workspace`; `bun run test:run`; `bun run test:e2e:local`
  - Lint: `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all -- --check`; `bun run lint`; `bun run type-check`
  - Build: `cargo build --workspace`; `bun run build`
  - Other: `bun run validate:locales`; `bun run diagrams:check`; `bun run website:build-static` (PowerShell tool only); `bun run coverage:check`

### Terms

| Term | Meaning |
| --- | --- |
| Default store | `backups/` beside the journal. Its behavior does not change. |
| Chosen folder | The folder that the user selects, for example `E:\Backups`. |
| External store | The folder that the app owns inside the chosen folder: `<chosen>/fenmark-<journal id>/`. |
| Catalog | Local record of the external store: `<app data>/user-backups/<journal id>/catalog.json`. Full metadata, the last known list, and the last result. |
| Outbox | `<app data>/user-backups/<journal id>/outbox/`. Verified local snapshots that wait for the copy. |
| Copy worker | Background thread that copies from the outbox to the external store. |

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Engine writes and lists the user store in one call | `create_snapshot(db, ctx, trigger)` | `crates/mini-diarium-core/src/backup/mod.rs` |
| The lock-time worker holds `backup_ops` for the whole snapshot | `snapshot_detached`; exit budget is 5 s | `src-tauri/src/commands/backup_triggers.rs` |
| The unlock snapshot is synchronous and holds `backup_ops` and `db` | `snapshot_after_unlock` | `src-tauri/src/commands/backup_triggers.rs` |
| Lists, health, verify, delete, restore and inspection read the store path directly | `LockedStore`, `backup_overview` | `src-tauri/src/commands/backup.rs:89`, `src-tauri/src/commands/backup_inspect.rs:66` |
| Adoption of an unknown file opens SQLite on the store path | `adopt` -> `describe_snapshot` | `crates/mini-diarium-core/src/backup/manifest.rs` |
| `relocate_backups` returns Ok when the old folder is not reachable, and deletes the full old folder | `remove_dir_all(old_dir)` | `crates/mini-diarium-core/src/backup/relocate.rs` |
| Store paths come from one function | `config::registered_paths` -> `JournalPaths` | `crates/mini-diarium-core/src/config.rs`, `src-tauri/src/commands/auth/mod.rs:35` |
| Entry dates, word counts and authentication labels are plaintext in every journal and snapshot file | `CREATE TABLE entries`, `auth_slots`; `describe_snapshot` reads them without a key | `crates/mini-diarium-core/src/db/schema/create.rs:156`, `crates/mini-diarium-core/src/backup/store.rs:746` |
| Portal paths can be detected | `is_portal_path` | `src-tauri/src/commands/auth/auth_journals.rs:20` |
| A normal password unlock also migrates v1 and v2 journals | `open_database` | `crates/mini-diarium-core/src/db/schema/open.rs` |
| A local-only journal needs the `auto_key` from `config.json`; a new registration has none | `add_journal_inner` sets `auto_key: None` | `src-tauri/src/commands/auth/auth_journals.rs:244` |
| Native dialogs must use the guard wrapper | `withDialogGuard` | `src/lib/dialog.ts` |

### Hard constraints

1. No I/O on a chosen folder while `db`, `paths`, `inspection` or `backup_ops` is locked — a disconnected share can block a call for minutes and the journal would not lock or unlock.
2. SQLite never opens a file in an external store — SQLite locking on SMB and FUSE is not reliable. Copy bytes, then open the local copy.
3. The app never creates a missing external store by itself after setup — an unmounted drive leaves an empty mount folder, and the app would fill the wrong disk.
4. The app deletes only files that match its snapshot, manifest or temporary names, and only inside the external store. Immediately before each read, write or delete, check that the store and the file are not a symlink or junction. Never `remove_dir_all` there — the chosen folder holds files of the user.
5. No path, journal name, count or date range in the external manifest, in failure records, or in logs — the chosen folder can be shared, and logs reach the debug dump.
6. `BackupRef` stays path-free. Only two new commands accept a path: "set the backup folder" and "recover from a file". Both validate the path in the backend — a general path argument would let the WebView read or delete any file.
7. A recovery never writes to the source file and never overwrites a file — the backup can be the only good copy.
8. Safety backups stay in app data and keep their abort rules — a chosen folder must not affect migration, key rotation or restore.
9. Lock order is `backup_ops -> inspection -> db -> paths` (`snapshot_after_unlock`, `src-tauri/src/commands/backup_triggers.rs:248`). Read `paths` only through `state.paths()`, which clones and releases. `catalog` is a leaf lock: code that holds it takes none of the four and does no I/O on the chosen folder. Never take or wait for the `external store` lock while one of the four is held — another order can deadlock lock, unlock and exit.
10. No new dependency with network access (`scripts/check-no-network.ps1`) — it breaks the no-network rule.
11. An operation that the UI stopped waiting for must not commit. Check the cancel flag, the session and the store epoch again under the commit lock — a late restore would replace new writing.
12. `JournalInfo` and `list_backups_unauthenticated` never contain the backup folder path, only `is_external` and the state — the lock screen must not show the path.
13. App code reaches core only through the façade, and never uses `rusqlite` — the API contract is `crates/mini-diarium-core/API.md`.

## Goal

The user can select any folder that the operating system offers for the user backups of a journal. A slow or missing folder never blocks the journal. The user can also turn a backup file into a journal again through a safe copy, without the original journal.

## Scope

- Per-journal setting for the backup folder, with validation, move of existing backups, and return to the default folder.
- Local staging, a copy worker, an offline state, and a retry.
- List, verify, delete, restore and inspection for backups in an external store.
- "Recover a journal from a backup file" in the journal picker.
- Policy text, user documentation, 10 locales, tests, and an ADR.

## Non-Goals

- Network connections, credentials for shares, or cloud APIs in the app.
- A chosen folder for safety backups.
- Support for Flatpak portal paths, or a change of the Flatpak permissions.
- More than one backup folder for each journal.
- TODO-0176 (failed journal move) and TODO-0178 (verify before rename) for the default store.

## Assumptions

- A normal unlock enforces the full authentication policy of a recovered copy. `open_database` and `perform_unlock` read the slots and the policy from the file itself.
- `JournalConfig` ignores unknown fields, so an older app version drops the new setting and uses the default folder. Task 2.1 verifies this.
- An SMB share that disappears returns an error or blocks only the calling thread. Task 1.2 verifies this.

## Open Questions

None. The approval of this plan includes the approval of the policy text below. The design choices are in the Decision Log.

### Policy text for approval

**`PHILOSOPHY.md`, "No network access".** Add at the end of the bullet:

> You can select a backup folder that is on a network drive, a mounted share or a cloud-synced folder. Fenmark then reads and writes files through the operating system, as it does for a local folder. It opens no network connection itself, asks for no server address and stores no network credentials. The operating system or your sync software moves the data, and only the backups, in which your writing is encrypted, and a small file that describes them (dates, triggers, sizes, checksums and a random journal identifier) go to that folder.

**`PHILOSOPHY.md`, "Cloud sync" in "What we don't do".** Replace the bullet:

> - Cloud sync (by design; offline only, but you can put the `.db` or the backup folder in any cloud-synced folder)

**`SECURITY.md`, "Offline only".** Add after "No data is transmitted to any server at any point.":

> One case depends on your choice: if you put a journal or its backup folder on a network drive, a mounted share or a cloud-synced folder, the operating system or your sync software sends those files over the network. Fenmark does not start, configure or see that connection.

Change the sentence before it to: "No data is transmitted to any server by the app at any point."

**`SECURITY.md`, "Local storage only".** Replace "User backups live beside the diary." with:

> User backups live beside the diary, or in a folder that you select. Your writing in those backups stays encrypted, but anyone with access to that folder can see how many backups exist, their dates, triggers, sizes and checksums, and a random journal identifier. They can also copy or delete the files, and read the unencrypted details of a journal file (see "Details that are not encrypted"). An attacker who gets a copy can try to guess your password offline, so use a strong password.

**`SECURITY.md`, "Backup file consistency".** Replace the last sentence with:

> Each folder has a plaintext manifest. Beside the diary and in app data it holds metadata such as dates, sizes, triggers and counts. In a folder that you select it holds only dates, triggers, sizes, checksums and a random journal identifier.

**`SECURITY.md`, "Threat Model".** Replace "In that scenario, the attacker sees only ciphertext." with:

> In that scenario, the attacker cannot read your writing. Some details of the file are not encrypted (see "Details that are not encrypted").

**`SECURITY.md`, "Offline file access".** Replace the first sentence, because it claims too much today:

> reading `diary.db` directly does not show your writing.

**`SECURITY.md`, "Known Security Limitations".** Add:

> - **Details that are not encrypted** — a journal file and each backup of it are SQLite databases. Titles, text, tag names, images, attached files and their names, daily headings and the font settings of each entry are encrypted. These details are not encrypted: the number of entries, their dates, word counts, creation and change times and lock state; the number, type and size of images and attachments, and which entries use them or share a tag; custom fonts; journal settings; and the types, names, public keys and times of your authentication methods. Anyone who has a copy of the file can read these details without a password.
> - **A selected backup folder can be out of date** — if the folder is not available, Fenmark keeps the newest automatic backup and a limited number of manual backups in app data and copies them later. Until then, the selected folder does not have your latest changes. Preferences shows this state.
> - **A recovered journal keeps its old credentials** — a journal that you recover from a backup file accepts the password and the key files from the time of that backup. A local-only journal has its key only on the original installation, and only while that journal stays in the journal list. Without that key, its backup cannot be opened.

## Milestones

### Milestone 1: Policy And Evidence

- Status: COMPLETED
- Purpose: Put the approved policy in place before code, and test the riskiest operating system behavior.
- Exit Criteria: The approved text is in both files, the ADR exists, and the spike result is recorded.

#### Task 1.1: Apply the approved policy text

- Status: COMPLETED
- Depends On: none
- Objective: `PHILOSOPHY.md` and `SECURITY.md` hold the approved text, and an ADR records the design.
- Steps:
  1. Apply the text from "Policy text for approval" without changes.
  2. Write `docs/decisions/2026-12-user-backup-folder.md`: store identity, catalog and outbox, offline rules, reduced manifest, recovery. Link it from the root `CLAUDE.md`.
  3. Suggested commit: `docs: allow a user-selected backup folder (TODO-0174)`.
- Validation: `git diff PHILOSOPHY.md SECURITY.md` matches the approved text; all links resolve.
- Notes: None.

#### Task 1.2: Spike — a share that disappears during a copy

- Status: SKIPPED
- Depends On: none
- Objective: Known behavior of write, flush and rename when an SMB share goes away.
- Steps:
  1. Write a throwaway Rust program in the session scratchpad that copies 200 MB in blocks to a UNC path.
  2. Ask the user before you create a local share. Without approval, use a removable or virtual drive, and record the limit.
  3. Remove the share during the copy. Record the error, the block time, and the state of the partial file.
- Validation: The result is in the task notes and gives a number for the UI time limit in task 3.3.
- Notes: No repository change.

### Milestone 2: Core Engine

- Status: COMPLETED
- Purpose: Tauri-free functions for the setting, the external store, the catalog, and recovery.
- Exit Criteria: `cargo test --workspace` and clippy pass. Default-store and safety-store tests pass without changes to their assertions.

#### Task 2.1: Configuration field and store location

- Status: COMPLETED
- Depends On: 1.1
- Objective: A journal can hold a chosen folder, and all code gets the user store as a typed location.
- Steps:
  1. Add `user_backups_dir: Option<String>` to `JournalConfig` (absent = default). Update the struct literals.
  2. Add `UserStore::{Default(UserBackupsDir), External(ExternalStore)}`. Make `registered_paths` and `JournalPaths` carry it, so that no caller can use an external path as a plain default path.
  3. Add the setter with a strict config read, as `set_user_backups_enabled` does.
  4. Keep a random journal ID that is safe as a folder name; refuse others.
  5. Save the path that the user selected, not the `\\?\` form from `canonicalize`.
  6. Keep `backups_folder` for the default store. Make `assign_backup_folder`, `repair_backup_folders`, `move_destination` and the start selection in `lib.rs` use the default location, not the external one. Run `assign_backup_folder` again on a return to the default store.
- Validation: Tests `config_without_folder_uses_default_store`, `folder_setting_round_trips`, `strict_setter_refuses_damaged_config`, `registered_paths_returns_external_store`, `repair_does_not_change_external_journal`, `return_to_default_avoids_sibling_collision`.
- Notes: Affected: `config.rs`, `backup/directories.rs`, `commands/auth/*`, `lib.rs`.

#### Task 2.2: Folder validation

- Status: COMPLETED
- Depends On: 2.1
- Objective: A bad folder is refused before any change.
- Steps:
  1. Require an absolute path to an existing directory. Refuse portal paths (move `is_portal_path` to core), for the selected and the canonical path.
  2. Compare canonical paths, so that symlinks, junctions and mapped drives cannot hide an overlap.
  3. Refuse a folder inside app data, inside a safety store, inside a default `backups/` store, or inside an external store of any journal.
  4. Create the external store, refuse a symlink or junction in its place, and do a write, flush, rename and delete test.
  5. For an external store that exists: accept a manifest with the same journal ID, refuse one with a different ID, and offer a rebuild when the manifest is missing or damaged.
  6. On Windows, check the reparse tag. Refuse symlinks and mount points, and allow cloud tags (`IO_REPARSE_TAG_CLOUD*`). `real_dir` in `lifecycle.rs` refuses all tags, so do not reuse it.
- Validation: One test for each refusal, plus `junction_to_app_data_is_refused` (Windows) and `symlink_to_app_data_is_refused` (Unix).
- Notes: Error messages must not start with "Failed to" and must not contain "schema" or "sqlite", because `mapTauriError` replaces such messages.

#### Task 2.3: Catalog, outbox and reduced manifest

- Status: COMPLETED
- Depends On: 2.1
- Objective: Decisions and lists use only local data.
- Steps:
  1. Add the catalog: snapshot metadata, pending files, last change counter, and last result (time and a fixed error category, no path). Write it atomically.
  2. Add the external manifest type with schema version, journal ID, and for each file: name, date, trigger, size and SHA-256. The type has no field for counts, ranges, slots or versions.
  3. Add `stage_snapshot`: apply the current trigger, dedup and one-hour rules to the catalog, then write and verify in the outbox.
  4. Limit the outbox: the newest automatic snapshot and at most 5 manual snapshots. When it is full, refuse "Back up now" with a clear message. Never remove a file that the worker reads.
  5. Add reconciliation from names, sizes and the external manifest. An unknown snapshot file gets the state "not verified"; SQLite does not open it. A hash in the catalog wins over a different hash in the external manifest; show such a file as damaged.
  6. Select a new file name against the outbox, the catalog and the clock.
- Validation: Tests `external_manifest_has_no_private_fields` (exact JSON keys), `dedup_works_while_folder_is_offline`, `outbox_limits_hold`, `name_is_unique_after_publish_in_same_second`, `changed_remote_hash_is_reported`, `reconcile_does_not_open_sqlite`.
- Notes: Metadata of an adopted file is filled when the user verifies or inspects its local copy.

#### Task 2.4: Copy, retention and cleanup in the external store

- Status: COMPLETED
- Depends On: 2.2, 2.3
- Objective: A complete copy appears in the external store, or the last good state stays.
- Steps:
  1. Add `publish_pending`: check that the store exists and its manifest has the journal ID; copy in blocks to a random temporary name; flush; read back and compare size and SHA-256; rename without overwrite; update the external manifest; update the catalog; remove the outbox file.
  2. Run the current retention policy only after a successful copy, and only when automatic backups are on (TODO-0173-01). Delete only owned names.
  3. Accept a cancel flag between blocks. Remove only owned temporary files that are older than 24 hours, because a second device or app instance can use the same store.
  4. Add one core function for a rename without overwrite: `MoveFileExW` without the replace flag on Windows; `hard_link` and `unlink` on Unix, with `create_new` as the fallback.
  5. Return typed results: `Published`, `Unavailable`, `NotOurStore`, `Full`, `Denied`, `Corrupt`.
  6. Put the file operations behind a small trait, so that tests can hold or fail each step.
- Validation: Fault tests at each step (`copy`, `flush`, `compare`, `rename`, `manifest`) show that earlier backups and the outbox stay. `missing_store_is_not_recreated` `foreign_files_are_never_deleted`, `retention_is_off_when_automatic_backups_are_off`, `two_publishers_do_not_damage_each_other` and `store_swapped_for_junction_is_refused` pass.
- Notes: None.

#### Task 2.5: Local staging for reads

- Status: COMPLETED
- Depends On: 2.4
- Objective: Restore, inspection, verify and entry restore read an external backup through a local copy.
- Steps:
  1. Add `stage_for_read(store, file_name)`: validate the name, copy to a unique local file, and compare it with the SHA-256 when known. The guard deletes the file on drop. For an inspection, keep the guard in `InspectedSnapshot` after the `db` field, so that SQLite closes the file first.
  2. Let `restore_from_snapshot` accept a staged source. Keep the safety snapshot, the identity checks and the swap.
  3. Remove old staged files at start.
- Validation: Tests `restore_from_external_uses_staged_copy`, `changed_external_file_is_refused`, `staged_copy_is_removed_on_drop`.
- Notes: The staged file is encrypted, as is each snapshot.

#### Task 2.6: Change of the folder

- Status: COMPLETED
- Depends On: 2.4, 2.5
- Objective: A change between default and external stores never loses a backup.
- Steps:
  1. If the old and the new store are the same place (canonical path and a test file), do nothing.
  2. Copy each backup to the new store and compare it. Record the exact files (name and SHA-256) that this change created.
  3. Take the locks again. Check the cancel flag, the session and the old setting. If a new snapshot appeared, release the locks and copy it too. Then save the config, publish the paths and increase the store epoch.
  4. After the commit, delete from the old store only the files in the record. If a copy fails, delete from the new store only the files in the record, and keep the old setting.
  5. Move the outbox to the new target: keep it for a new external store, or publish it into the default store. Keep the metadata of the catalog or manifest.
  6. If the old store is not available, let the user continue. Report "old backups stay in the old folder". Never report an empty move, and never wait for a blocked worker.
  7. If the user does not want to move backups, change the setting and do step 5.
- Validation: Tests for default to external, external to external, external to default, failure in the middle, an old store that is offline, and the option not to move. Also `same_store_alias_changes_nothing`, `snapshot_during_change_is_kept`, `rollback_keeps_files_that_existed`, `pending_files_survive_change`.
- Notes: Do not use `relocate_backups` for an external store.

#### Task 2.7: Recovery engine

- Status: COMPLETED
- Depends On: 2.4
- Objective: A backup file becomes a new, unregistered journal file through a safe copy.
- Steps:
  1. Add the preparation of a recovery (`stage_recovery`, then `StagedRecovery::check`; see the decision log): before the copy, require a regular file, the `.db` extension, the SQLite header and a size of at most 16 GiB. Then copy to a unique staging folder in app data; compare size and hash; refuse a file that is not a journal, fails the integrity check, or has a newer schema (`ensure_backup_readable`). Return the date, the accepted sign-in types and the "all methods" rule.
  2. If a local-only slot is the only slot, test the local keys of the registered journals on this device. Return a match without a key in any message. If there is no match, refuse with a clear message. If another slot exists, do not use a local key. Refuse a v3 or newer file without slots.
  3. Add `publish_recovery(prepared, folder, filename)`: copy to a temporary name in the folder, flush, compare, and use the rename from task 2.4.
  4. Remove old recovery staging at start.
  5. Make `peek_auth_slot_types` report a password for v1 and v2 files. These files have no `auth_slots` table, so the unlock screen shows an error today.
- Validation: Tests for a valid file, wrong format, damaged file, newer schema, v1 and v2 files, source bytes unchanged, target that exists, local-only with and without a matching key, and a local-only slot together with a password. Also a non-SQLite file, a file that is too large, and `peek_reports_password_for_legacy_file`.
- Notes: See DEC-004 and DEC-005.

### Milestone 3: App Commands

- Status: COMPLETED
- Purpose: Connect the engine to the triggers and commands without slow I/O under locks.
- Exit Criteria: With a held copy, lock, unlock, switch, move, exit and safety snapshots finish in the usual time.

#### Task 3.1: Copy worker

- Status: COMPLETED
- Depends On: 2.4
- Objective: One background worker for each external store.
- Steps:
  1. Add a worker registry to `DiaryState`. A second request while a copy runs sets a "run again" mark.
  2. Start the worker after a snapshot, from "Back up now", and at app start for each registered journal with pending files. The files are encrypted, so no unlock is necessary.
  3. Emit a path-free event `backups-changed` with the journal ID when a run ends. Do not use the `menu-` prefix.
  4. On journal removal or a folder change, cancel the worker. A late worker must check the store epoch before each catalog write and each outbox delete.
  5. Exit does not wait for the worker.
  6. At start, remove `user-backups/<id>/` folders without a registration. Use a strict config read, as `clean_orphans` does.
- Validation: Tests `held_copy_does_not_hold_journal_locks`, `second_request_runs_once_more`, `old_epoch_worker_changes_nothing`, `damaged_config_removes_no_orphans`.
- Notes: Hold the copy with the trait from task 2.4, not with sleeps.

#### Task 3.2: Triggers

- Status: COMPLETED
- Depends On: 2.3, 3.1
- Objective: Unlock, lock, exit and manual triggers write locally first.
- Steps:
  1. For an external store, call `stage_snapshot` under the current locks, release them, then notify the worker.
  2. Keep the exit budget of 5 s for the local part only. The next start copies pending files.
  3. "Back up now" reports "saved" only after the copy. If the folder is not available, it reports "waiting for the folder".
  4. Make `create_backup_now` asynchronous.
  5. Keep the default path unchanged.
- Validation: Tests for each trigger with an external store that is available, offline and held. Current trigger tests pass.
- Notes: Affected: `backup_triggers.rs`, `exit.rs`, `auth_core.rs`.

#### Task 3.3: Commands that read the catalog

- Status: COMPLETED
- Depends On: 1.2, 3.1
- Objective: The UI gets the list and the state without contact with the folder.
- Steps:
  1. `list_backups`, health and the overview use the catalog for an external store. The unauthenticated payload gets only `is_external` and the state.
  2. Add `get_user_backups_folder`, which needs an unlocked journal. This is the only command that returns the path.
  3. The debug dump gets `external: true` and the result category, and no path.
  4. Add an asynchronous refresh that reconciles the catalog with the folder.
- Validation: Tests with offline and held stores; `folder_path_needs_unlock`; `test_the_unauthenticated_payload_carries_no_user_content` also covers an external store.
- Notes: Affected: `commands/backup.rs`, `commands/debug.rs`.

#### Task 3.6: Commands that read or change files

- Status: COMPLETED
- Depends On: 2.5, 3.2, 3.3
- Objective: Slow store operations never block the UI and never commit late.
- Steps:
  1. Make verify, delete, delete all, reveal, restore, `check_backup_credentials` and `open_backup_readonly` asynchronous (`run_blocking`).
  2. Stage first without journal locks. Then take the locks and check the cancel flag, the session and the journal again.
  3. After the time limit from task 1.2, set the cancel flag and return "The backup folder does not answer". Allow one UI operation at a time for each store; refuse a second one at once.
  4. Reveal selects its target from the catalog, without SQLite.
  5. "Delete all user backups" also clears the outbox. If the folder is offline, report which part stays.
- Validation: `restore_after_time_limit_changes_nothing`, `inspection_after_time_limit_installs_nothing`, `restore_after_journal_switch_is_refused`, `second_operation_fails_fast`, and a held-store test for each command.
- Notes: Affected: `commands/backup.rs`, `commands/backup_inspect.rs`.

#### Task 3.4: Folder command and guards

- Status: COMPLETED
- Depends On: 2.6, 3.6
- Objective: The folder can change through one validated command, and all related flows know it.
- Steps:
  1. Add `set_user_backups_folder(journal_id, folder, move_existing)`. It needs an unlocked journal and runs in the blocking pool.
  2. A journal move leaves an external store where it is.
  3. Removal of a journal keeps the external store, and removes its catalog and outbox.
  4. `is_backup_location` and `ensure_safe_destination` refuse external stores of all journals and `<app data>/user-backups/`. Compare with the selected path and with the canonical path that setup saved in the catalog. Never call `canonicalize` or `exists` on an external store there.
  5. Return path-free warnings for a local-only journal, and on Windows for a folder inside AppData.
- Validation: Tests for the move, the removal, both guards with an offline store, and a locked journal.
- Notes: Affected: `auth_directory.rs`, `auth_journals.rs`, `attachments.rs`, `lib.rs`.

#### Task 3.5: Recovery commands

- Status: COMPLETED
- Depends On: 2.7
- Objective: The picker can prepare, publish or cancel a recovery.
- Steps:
  1. Add `prepare_journal_recovery(path)`, which returns a random token and path-free information. Keep the staged path only in backend state. Accept a portal path for the source file.
  2. Add `finish_journal_recovery(token, name, folder, filename)`: lock an open journal first, then validate as in `add_journal`, publish, register, and select the journal. Refuse a portal path for the target. Copy a matching local key to the new registration.
  3. If the registration fails, remove the new journal file.
  4. Add `cancel_journal_recovery(token)`. A new preparation replaces an old one.
  5. Make the prepare and finish commands asynchronous (`run_blocking`).
- Validation: Tests for success, a bad token, a registration failure, cancel, and no key in the IPC result. A test confirms that "require all methods" applies to the recovered journal.
- Notes: The normal unlock screen opens the journal.

### Milestone 4: User Interface

- Status: COMPLETED
- Purpose: Clear control of the folder, its state, and recovery.
- Exit Criteria: Component tests pass, and all 10 locales are valid.

#### Task 4.1: Backup folder in Preferences

- Status: COMPLETED
- Depends On: 3.4
- Objective: The Backups panel shows and changes the folder.
- Steps:
  1. Add typed wrappers in `src/lib/tauri/backup.ts` and error mappings in `src/lib/errors.ts`.
  2. In `BackupsPanel.tsx`, show the current folder, "Change folder" and "Use the default folder". The lock-screen mode shows no path and no change controls.
  3. Ask whether to move the existing backups. Give "Move" the initial focus.
  4. Show "Waiting for the folder" with the date of the last copy, and a "Try again" button. Refresh on `backups-changed`.
  5. Show the warnings from task 3.4. On Flatpak, explain that a portal path is refused.
  6. In `PreferencesDataTab.tsx`, do not offer to move backups, and do not show the "backups stayed" message, when the store is external.
- Validation: Vitest tests for change, cancel, move choice, offline state, retry, lock-screen mode, warnings, and a journal move with an external store.
- Notes: Use `open` from `src/lib/dialog.ts`. Put the folder part in a new component, because the panel has 783 lines.

#### Task 4.2: Recovery in the journal picker

- Status: COMPLETED
- Depends On: 3.5
- Objective: The user can recover a journal without the original one.
- Steps:
  1. Add "Recover a journal from a backup file…" to `JournalPicker.tsx`, with a separate form component.
  2. Pick the file, show its date and sign-in types, then ask for a name and a location. Use the current save dialog; on Flatpak use the default folder and a filename field.
  3. Explain that the old password or key file of that date applies.
  4. Cancel removes the staged copy. After success, load the journal list again and show the unlock screen.
- Validation: Vitest tests for success, cancel, damaged file, target that exists, a local-only refusal, and Flatpak.
- Notes: None.

#### Task 4.3: Locales

- Status: COMPLETED
- Depends On: 4.1, 4.2
- Objective: All 10 locales have the new text.
- Steps:
  1. Add the keys to `src/i18n/locales/` and translate them.
- Validation: `bun run validate:locales` passes.
- Notes: None.

### Milestone 5: End-To-End Proof And Documentation

- Status: COMPLETED
- Purpose: Prove the complete flows and update every document that they affect.
- Exit Criteria: Both E2E flows pass on Windows, and no document says that user backups are always beside the journal.

#### Task 5.1: Find affected documents

- Status: COMPLETED
- Depends On: none
- Objective: A complete list of statements that become wrong.
- Steps:
  1. Search `website/docs-src`, `docs/`, `README.md` and all `CLAUDE.md` files for the backup location, manifest and network statements.
- Validation: The list is in the companion notes file.
- Notes: Known: `09-backups.md`, `07-preferences.md`, `10-faq.md`, `00-getting-started.md`, both backup ADRs, `API.md`, `src-tauri/CLAUDE.md`, `src/CLAUDE.md`.

#### Task 5.2: E2E flows

- Status: COMPLETED
- Depends On: 4.1, 4.2
- Objective: Tests cover the real app for both features.
- Steps:
  1. Add a spec that sets a temporary folder, makes a backup, renames the folder away, writes an entry, uses "Back up now", locks and unlocks, puts the folder back, and sees the pending copy arrive. The one-hour rule would skip an automatic snapshot.
  2. Add a spec that recovers a journal from that backup file and unlocks it.
  3. Use a registered journal, because the clean E2E mode has no journal ID by default. Set the paths through the IPC commands or an intercepted dialog, because WebdriverIO cannot use native dialogs. Restore the fixture in `finally`.
- Validation: `bun run test:e2e:local` passes. Each new spec fails when its feature is disabled.
- Notes: New test IDs go into the table in `src/CLAUDE.md`.

#### Task 5.3: Manual check on Windows

- Status: COMPLETED
- Depends On: 4.3
- Objective: Real dialogs and a real second drive or share work.
- Steps:
  1. Use the `tauri-agent-dev` skill with a throwaway journal.
  2. Check the folder change, a missing folder, a restore, a recovery, and the text at the minimum window size.
- Validation: Screenshots reviewed; results in the task notes. State which platforms were not tested.
- Notes: macOS and Flatpak need a check by the maintainer.

#### Task 5.4: Documentation

- Status: COMPLETED
- Depends On: 4.3, 5.1
- Objective: Users and agents get correct instructions.
- Steps:
  1. Update each document from task 5.1. Explain setup, the waiting state, what others can see in the folder, sync folders, Flatpak, MSIX, and recovery on a new computer.
  2. State clearly that a backup of a local-only journal needs the original installation.
  3. Update `API.md`, the backup gotcha in `src-tauri/CLAUDE.md`, and the settings inventory ADR.
  4. Run `bun run website:build-static`.
- Validation: The website build passes; a search for the old statements in `website/docs-src/`, `README.md`, `PHILOSOPHY.md`, `SECURITY.md` and `CLAUDE.md` files gives no result (grep exits 1).
- Notes: Never edit generated files in `website/docs/`.

### Milestone 6: Cleanup And Final Verification

- Status: COMPLETED
- Purpose: Ensure the repository contains only intentional final artifacts and the complete change is verified.
- Exit Criteria: Intermediate artifacts are removed, the `## Pre-flight Checks` list passes, all final verification passes, and the plan status is COMPLETED.

#### Task 6.1: Security review of the change

- Status: COMPLETED
- Depends On: 5.2, 5.3, 5.4
- Objective: The change agrees with the hard constraints and the approved text.
- Steps:
  1. Load the `security-stance` skill and review the diff in this session, without subagents.
  2. Check each hard constraint against the code. Fix each finding.
- Validation: A result for each of the 13 constraints is in the task notes or the companion notes file.
- Notes: None.

#### Task 6.2: Cleanup Intermediate Artifacts

- Status: COMPLETED
- Depends On: 6.1
- Objective: Remove artifacts created only to support implementation.
- Steps:
  1. Remove spike code, test folders, test shares and logs.
  2. Keep tests, fixtures, documents and generated website files.
- Validation: `git status --short` shows only intended changes.
- Notes: Do not remove user files.

#### Task 6.3: CHANGELOG and TODO

- Status: COMPLETED
- Depends On: 6.1
- Objective: Project records are complete.
- Steps:
  1. Add `CHANGELOG.md` entries under Unreleased: Added (folder, recovery) and Security (what a selected folder shows).
  2. Close and archive TODO-0174 with the `todo-manager` skill.
- Validation: The `todo-manager` validation passes.
- Notes: None.

#### Task 6.4: Final Verification

- Status: COMPLETED
- Depends On: 6.2, 6.3
- Objective: Validate the integrated change after cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Do the check in `## Final Verification`.
  3. Fix failures and run again until all pass, or record the blocker.
- Validation: All commands pass.
- Notes: None.

## Project Gates

- The user approves this plan and the policy text before any implementation.
- No commit or push without an explicit request. Suggest the message only. No agent attribution.
- No subagents without a request.
- Ask the user before you create a network share or start Docker Desktop.
- Follow `docs/best-practices/POST_TASK_BEST_PRACTICES.md` before you report completion.
- Tests for a fix or a guard must fail before the change and pass after it.

## Pre-flight Checks

- [x] `cargo fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `bun run type-check`
- [x] `bun run lint`
- [x] `bun run test:run`
- [x] `bun run validate:locales`
- [x] `bun run diagrams:check`
- [x] `bun run test:e2e:local`
- [x] `bun run pre-commit` (includes the coverage gate): 16 of 17 steps pass. The CRAP gate reports only the known Windows drift of `build_debug_dump`, which the Linux CI run decides (DEC-032)
- [x] `scripts/check-no-network.ps1`

## Decision Log

The entries are in the companion file [decisions](2026-12-21-user-backup-folder-and-journal-recovery-decisions.md).
The accepted decisions TODO-0174-01 stay in force.

## Final Verification

With a throwaway journal on Windows: select a folder on another drive, make a backup, make the folder unavailable, write an entry, lock, unlock and exit. No step waits for the folder. Make the folder available and see the pending backup arrive. Then remove the journal from the list, recover it from that backup file, unlock it with its password, and see the entry. The hash of the source file does not change.

## Approval Gate

Approved by the maintainer on 2026-12-21, including the policy text and the two more manifest fields (DEC-003).

## Plan Self-Check

```
$ python .claude/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-21-user-backup-folder-and-journal-recovery-plan.md
W001 warning 0: Tracking says tracked but git does not track this file
0 error(s), 1 warning(s)
```

Run: 2026-12-21. W001 is acceptable: the file is new, and the user decides when to commit.

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a decision entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
