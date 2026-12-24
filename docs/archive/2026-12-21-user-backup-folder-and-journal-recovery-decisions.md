# User backup folder and journal recovery — decisions

Companion of [the plan](2026-12-21-user-backup-folder-and-journal-recovery-plan.md). Append only.

### DEC-001 — Catalog and outbox in app data

- Date: 2026-12-21
- Task: 2.3
- Decision: Keep a local catalog and a local outbox for each external store.
- Rationale: The folder can be offline, and the reduced manifest cannot hold the change counter or counts. App data already holds the same metadata for safety backups.

### DEC-002 — The app does not recreate a missing external store

- Date: 2026-12-21
- Task: 2.4
- Decision: After setup, a missing store or a store of another journal is "not available". The user can select the folder again.
- Rationale: An unmounted drive can leave an empty folder on the system disk. A new store there would look like a good backup.

### DEC-003 — External manifest holds the journal ID and hashes

- Date: 2026-12-21
- Task: 2.3
- Decision: Add the random journal ID and a SHA-256 for each file to the dates, triggers and sizes of TODO-0174-01.
- Rationale: The folder name already shows the ID, and the hash describes only encrypted bytes. The app needs both to find a wrong drive or a damaged copy.

### DEC-004 — Recovery uses the normal unlock screen

- Date: 2026-12-21
- Task: 2.7
- Decision: Publish and register the copy first. Then the normal unlock applies.
- Rationale: The normal path already enforces all sign-in rules. A second sign-in path would duplicate security code. A wrong password leaves a registered journal, as "Open existing" does today.

### DEC-005 — Old and local-only backups in recovery

- Date: 2026-12-21
- Task: 2.7
- Decision: Accept v1 and v2 files, because the normal password unlock migrates them. Accept a local-only file only with a matching local key on this device or another sign-in method.
- Rationale: No legacy code is necessary, and the user does not get a journal that can never open.

### DEC-006 — Removal keeps external backups

- Date: 2026-12-21
- Task: 3.4
- Decision: Removal of a journal from the list keeps the external store. A new registration gets a new ID and a new store.
- Rationale: This agrees with the current rule for user backups. The recovery command can use the old files.

### DEC-007 — The journal must be unlocked for a folder change

- Date: 2026-12-21
- Task: 3.4
- Decision: The lock screen cannot change the folder.
- Rationale: The folder path and the destination are private, and a person without the credentials must not redirect backups.

### DEC-008 — Older app versions

- Date: 2026-12-21
- Task: 2.1
- Decision: An older version ignores the setting and uses the default folder.
- Rationale: No backup is lost. A block of older versions would cost more than it gives.

### DEC-009 — External review of the plan

- Date: 2026-12-21
- Task: 1.1
- Decision: An external reviewer (Gemini Neon) checked the plan before approval and answered "do not approve". The plan now includes the confirmed findings.
- Rationale: The main findings were checked against the code: lock order, folder change, late commits, and the policy text.

### DEC-010 — A local key is copied only for a local-only backup

- Date: 2026-12-21
- Task: 2.7
- Decision: Changes DEC-005. If the backup also has a password or key-file slot, recovery does not copy the local key.
- Rationale: The unlock screen hides the password form when a local key exists. The copy must ask for its normal sign-in method.

### DEC-011 — No detection of MSIX or of the same disk

- Date: 2026-12-21
- Task: 3.4
- Decision: Give a warning only from a path comparison with AppData. Describe the other cases in the documentation.
- Rationale: Detection needs new unsafe Windows calls for a warning only.

### DEC-012 — Limits for the outbox and the recovery file

- Date: 2026-12-21
- Task: 2.3
- Decision: At most 5 pending manual snapshots, and at most 16 GiB for a recovery file.
- Rationale: A full system disk would stop safety backups. The security rules require a limit for each command that reads a file.

### DEC-013 — Effect of an older app version

- Date: 2026-12-21
- Task: 2.1
- Decision: Extends DEC-008. An older version removes the folder setting when it saves `config.json`. The user must then select the folder again.
- Rationale: `JournalConfig` ignores unknown fields when it reads, and does not write them back. The external backups stay.

### DEC-014 — The share test moves to the manual check

- Date: 2026-12-21
- Task: 1.2
- Decision: Skip the spike. Use a fixed time limit of 15 s for the UI. Test a real share in task 5.3, with the approval of the user.
- Rationale: A local share needs administrator rights, and the only network drive on this machine belongs to the user. The design must hold for a call that blocks for any time, and tests with a held copy prove that without a share.

### DEC-015 — The external store is a separate field

- Date: 2026-12-21
- Task: 2.1
- Decision: `registered_paths` keeps the default store. `JournalPaths` gets an optional external store, instead of an enum in place of `user_backups`.
- Rationale: The default folder is still necessary for collisions, moves and the return to the default store. Existing code and its tests do not change, and code that wants the external store must name it.

### DEC-016 — The time limit counts time without progress

- Date: 2026-12-21
- Task: 3.6
- Decision: A UI operation on the folder stops after 15 s without progress, not after 15 s in total.
- Rationale: A large journal on a slow share can need minutes, and each finished block shows that the folder answers.

### DEC-017 — Links are found with the standard library

- Date: 2026-12-21
- Task: 2.4
- Decision: Use the link check of std (is_symlink) for symlinks and junctions.
- Rationale: It covers both on Windows, and needs no new unsafe code.

### DEC-018 — Marks for files in use are counts

- Date: 2026-12-21
- Task: 2.5
- Decision: The in-use mark of a file is a counter.
- Rationale: Two reads of one backup can overlap.

### DEC-019 — Files without a known hash are not in the external manifest

- Date: 2026-12-21
- Task: 2.4
- Decision: The external manifest names only files whose checksum is known.
- Rationale: An entry without a checksum cannot protect a delete.

### DEC-020 — The caller finds out whether the old folder answers

- Date: 2026-12-21
- Task: 2.6
- Decision: FolderChange::begin gets this as an option.
- Rationale: Only the app crate has a time limit.

### DEC-021 — The busy mark stays until the blocked call returns

- Date: 2026-12-21
- Task: 3.6
- Decision: A second operation is refused until the blocked thread ends. An unused result is dropped on that thread, before the mark is removed.
- Rationale: A rollback of a stopped folder change could otherwise delete files of the next change.

### DEC-022 — The lock closes an inspection twice

- Date: 2026-12-21
- Task: 3.6
- Decision: The lock closes the open backup again after it takes the connection.
- Rationale: An open that passed its check before the lock could otherwise leave a decrypted backup in memory.

### DEC-023 — A journal move still takes leftover default backups

- Date: 2026-12-21
- Task: 3.4
- Decision: A move leaves the external store, but moves backups that stayed in the default folder.
- Rationale: The default folder belongs to the journal folder.

### DEC-024 — One nullable external object in the overview

- Date: 2026-12-21
- Task: 3.3
- Decision: The payload has the object external, or null, instead of a separate flag.
- Rationale: A flag and a state could contradict each other.

### DEC-025 — Recovery has two steps

- Date: 2026-12-21
- Task: 2.7
- Decision: stage_recovery copies under the time limit. StagedRecovery::check then tests the local copy without a limit.
- Rationale: The check of a large local file is slow, but it does not depend on the source drive.

### DEC-026 — The same folder again repairs the store

- Date: 2026-12-21
- Task: 3.4
- Decision: A second selection of the current folder prepares the store again.
- Rationale: The user needs one explicit way to repair or create a store, and the app must not do it alone.

### DEC-027 — The copy worker is stopped during a change

- Date: 2026-12-21
- Task: 3.4
- Decision: A request during a change starts after it.
- Rationale: A worker that writes to the old folder during the change would make the copied list wrong.

### DEC-028 — No recovery to a path in the journal list

- Date: 2026-12-21
- Task: 3.5
- Decision: The command refuses a target path of a journal that is in the list, also when its file is missing.
- Rationale: Two registrations of one path would share one key and one backup history.

### DEC-029 — In-app question before a restore and a delete

- Date: 2026-12-21
- Task: 5.3
- Decision: BackupsPanel asks through confirmInApp and waits for the answer. ESLint refuses window.confirm in src.
- Rationale: The Tauri dialog plugin replaces window.confirm with a function that returns a promise. The promise is always truthy, so Restore and Delete started before the user answered. Released versions have this fault. The E2E spec hid it with a stub, so the spec now clicks Cancel and Confirm.

### DEC-030 — Valid journal ID in the dev sandbox

- Date: 2026-12-21
- Task: 5.3
- Decision: The seed of the dev sandbox uses an ID of 16 hex digits.
- Rationale: The app makes such IDs, and the external store refuses other IDs. The old seed ID made the folder check impossible in the sandbox.

### DEC-031 — Texts and layout after the manual check

- Date: 2026-12-21
- Task: 5.3
- Decision: The AppData warning names the AppData folder, the backups dialog has no wrong description, and the journal picker uses min-h-full.
- Rationale: The check covers all of AppData and not only app packages. The hidden description said that backups stay on this device. The page background ended before the end of the recovery form at the minimum window size.

### DEC-032 — Function splits for the CRAP gate, and Windows drift that stays

- Date: 2026-12-21
- Task: 6.4
- Decision: Seven functions that got new branches are split without a change in behaviour. The baseline is not changed. load_journals and build_debug_dump can still fail the local gate on Windows.
- Rationale: Their complexity equals the Linux baseline. The local coverage tool gives count 0 to comments, blank lines and lines in code that ran, also in files that this change does not touch. The Linux CI run decides.

### DEC-033 — Fixes after the external review

- Date: 2026-12-22
- Task: 6.4
- Decision: Fixed: flush every 8 MiB during a copy; a cancelled copy starts again after a refused change; damaged backups do not count in the health; an error in the same-folder test stops the change, and the test file goes into the new store; an I/O error on the catalog is not an empty catalog; the session gets the new location without a second read of config.json; an error after the registration is not a failed recovery; no 'folder was changed' text after a repair. BackupsPanel uses one run() helper. Not changed: a crash during a recovery can leave one encrypted temporary file in the target folder; the overview reads the catalog three times; the journal move reads the backup list twice.
- Rationale: The review was requested by the user. Each fix with a testable failure has a test that failed before it. The points that stay are self-correcting or harmless.

### DEC-034 — Consent before waiting backups are deleted

- Date: 2026-12-22
- Task: 6.4
- Decision: The journal picker shows the number of waiting backups and keeps Remove disabled until the user selects 'Delete these backups'. remove_journal gets the confirmed number and refuses when more backups wait or when they cannot be counted. The count uses the local data and not the folder setting. The cleanup at app start keeps waiting backups of a journal that is not in the list.
- Rationale: The user requires an explicit confirmation when backups get deleted. The check in the backend covers a backup that appears while the dialog is open.

### DEC-035 — Paths of the mentioned backups

- Date: 2026-12-22
- Task: 6.4
- Decision: get_backup_places replaces get_user_backups_folder. It works for a locked journal and gives the folders of the user, safety and waiting backups. The Backups panel and the Remove dialog show them. The lock screen still shows no path.
- Rationale: The user asked for the location, because a number alone is not useful. The picker already shows the path of each journal, so the unlock condition gave no protection there. Fact 12 of this plan stays for the lock screen.
