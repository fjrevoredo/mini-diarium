# Safety backups and user backups: planning decisions

Companion of [the plan](2026-12-16-safety-backups-and-user-backups-plan.md). Date of all entries: 2026-12-16.
They become valid when the maintainer approves the plan. The product decisions of 2026-12-14 are in TODO-0173-01.

### DEC-001 — A collision gets a saved folder name

- Task: 1.2
- Decision: The first registered journal keeps `backups/<stem>/`. A later one with the same stem in the same folder gets `backups/<full filename>.backups/`, saved in `config.json`.
- Rationale: No existing file moves, and the name does not change when the other journal is removed. The full filename alone is not enough, because `work` has no extension and would collide again. Old mixed files cannot be sorted without opening each one, so they stay.

### DEC-002 — A journal key in place of the raw ID

- Task: 2.1
- Decision: A normal ID is the folder name. An unusual ID becomes hex. A journal without an ID uses `unregistered`.
- Rationale: `config.json` can be edited, so the ID is not a safe path component by itself. `MINI_DIARIUM_DATA_DIR` has no journal entry but still needs a place for a migration copy.

### DEC-003 — Old files stay in the user list

- Task: 4.2
- Decision: Legacy safety copies appear under "Your backups" with their current reason label.
- Rationale: The list shows what is in the folder. A copy in another list than its folder would make "Open folder" wrong.

### DEC-004 — 12 months count from the date of the copy

- Task: 2.2
- Decision: The protection of a legacy safety copy ends 12 months after its creation, not 12 months after the update.
- Rationale: It needs no new saved date. A copy older than 12 months already followed the normal rules before the update.

### DEC-005 — Safety copies can be deleted in the panel

- Task: 4.2
- Decision: Each safety copy has a delete action with its own question. There is no "delete all" and no switch.
- Rationale: The app tells users to delete old backups after a removed credential or a replaced key (`src/i18n/locales/en.ts:520`, `en.ts:580`). Without a delete action that advice cannot be followed.

### DEC-006 — A clear message for a full disk in place of a check before the write

- Task: 2.4
- Decision: Detect the "disk full" error and show one fixed text. Do not measure the free space first.
- Rationale: The safety copy is complete and verified before the risky write starts, so a full disk leaves the journal unchanged. A check before the write needs a new dependency and can still be wrong a moment later.

### DEC-007 — Wrong routing is an error

- Task: 2.1
- Decision: The trigger decides the store in one exhaustive function, and `create_snapshot` refuses a mismatch. The open functions accept only the safety folder type.
- Rationale: Today one path value is passed through all call sites. With two plain paths, an exchange of the two compiles and stays unnoticed.

### DEC-008 — The switch acts first, then the question about files

- Task: 4.3
- Decision: The switch is saved before the delete question appears. Closing the question keeps the files.
- Rationale: The two choices are independent. An interrupted dialog never deletes a file and never undoes the switch.

### DEC-009 — An unreadable switch means on

- Task: 3.1
- Decision: If the config cannot be read at the time of use, Fenmark makes the backup. The setter itself refuses a malformed config.
- Rationale: An extra backup is harmless. A missing backup and an overwritten config are not.

### DEC-010 — Deletion in the user store by file name pattern

- Task: 3.2
- Decision: Delete only Fenmark's own file names. Remove the folder only when it is empty.
- Rationale: The folder is visible to the user and can hold other files.

### DEC-011 — One value for all journal paths

- Task: 2.3
- Decision: One mutex holds the journal ID, the database path and both store paths.
- Rationale: The current two mutexes are written one after the other. A third and fourth one would make a mixed state more likely.

### DEC-012 — Each destructive operation is its own kind

- Task: 2.2
- Decision: "Newest of each kind" counts every operation name on its own, for example import and key replacement.
- Rationale: A series of imports must not push out the only copy from before a key replacement. The set of names is small and fixed in code, so the protected set stays small.
