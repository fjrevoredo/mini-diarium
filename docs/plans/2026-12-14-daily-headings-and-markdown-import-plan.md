# Daily headings and Markdown import (TODO-0171, TODO-0172)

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

- Updated: 2026-12-15 22:12 UTC
- State: All tasks are done and reviewed. Nothing is committed.
- Green / Red: pre-commit, cargo test, clippy, build, locales; E2E passes except for the races in TODO-0180
- Next runnable: none
- Live environment: none
- Next IDs: Task 4.6; DEC-006
- Risks: macOS and Linux are not checked by hand
- Stop: gate — the maintainer asks for the commits

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master` (trunk-based, no feature branches), facts checked against `eea081d4` on 2026-12-15. That commit includes PR #421 (editor sessions, save queue, search).
- Stack: Tauri 2, Solid 2 (`onSettled`, two-argument `createEffect`), TipTap 3, Rust workspace `crates/mini-diarium-crypto` → `crates/mini-diarium-core` → `src-tauri`, SQLite schema v15.
- Exact commands (PowerShell tool, repo root):
  - Test: `bun run test:run`, `cargo test --workspace`, `bun run test:e2e:local`
  - Lint: `bun run type-check`, `bun run lint`, `cargo clippy --workspace --all-targets -- -D warnings`
  - Build: `bun run build`
  - Docs: `bun run website:build-static`, `bun run validate:locales`
- Origin: a user who comes from another diary app wrote by email. Every day they type the same sub-headings (Private, Business, Health). Their workaround is Import Markdown with one file per heading, which adds a separator line. They want headings **on demand**, because automatic headings leave empty sections on days without that topic.
- Phase 0 is TODO-0171, phase 1 is TODO-0172. The backup phases (TODO-0173, TODO-0174) are not part of this plan.

### Accepted product decisions (maintainer, 2026-12-14)

- One ordered heading list per journal, as plain text. Not several rich templates.
- The list is not part of the JSON export.
- **Insert rules**: if the cursor is in an empty top-level paragraph, the H2 heading replaces it. Otherwise the heading goes after the current top-level block. It never splits or deletes text. An empty paragraph follows the heading and gets the cursor. "Insert all" does the same for the full list and puts the cursor under the first heading.
- Nothing is inserted without a user action.
- **Shortcuts**: `Mod+1`…`Mod+9` insert heading 1…9. Match on `e.code`. Exclude Alt and Shift. Act only when the editor has the focus, the entry is not locked and no overlay is open.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| The separator | `setHorizontalRule()` in the append branch of `handleImportMarkdown` | `src/components/layout/EditorPanel.tsx:273` |
| Its test mock | The mock chain has only `setHorizontalRule`; no test covers the append branch | `src/components/layout/EditorPanel.integration.test.tsx:161-167`; its type at line 51 |
| Schema version | 15, with literal `15` in 10 test assertions | `crates/mini-diarium-core/src/db/schema/mod.rs:122`; `grep -rn "version.*, 15)" crates` |
| Migration registry | `PENDING_STEPS: [MigrationStep; 12]` | `crates/mini-diarium-core/src/db/schema/migrations/mod.rs:40` |
| Bump checklist and tripwire | `MARKER_DECIDED_FOR_SCHEMA_VERSION`, `EXPECTED_MARKER` | `crates/mini-diarium-core/src/db/schema/compat.rs` (module doc, tests) |
| Encrypted inventory for key rotation | Module table and the `reencrypt_*` calls in `rotate_master_key` | `crates/mini-diarium-core/src/auth/rotate.rs:9-24` |
| Snapshot verifier | `verify_key_decrypts`, `verify_attachment_columns` | `crates/mini-diarium-core/src/backup/store.rs:573`, `store.rs:670` |
| Encryption helpers for queries | `encrypt_for_storage`, `decrypt_utf8` | `crates/mini-diarium-core/src/db/queries/mod.rs:31` |
| Session state pattern with a stale-reply token | `loadAllTags`, `resetTagsState` | `src/state/tags.ts:33-60` |
| Where session data loads | `loadAllTags()` in `prepareUnlockedSession()` (`Promise.allSettled`) and in `refreshAfterRestore()` (`Promise.all`) | `src/state/auth.ts:67`; `src/state/session.ts:45-50` |
| A failed refresh after a restore locks the journal | `reconcileSession` catches the error and calls `closeUnconfirmed`. No session is published during the refresh, so `captureEditorSession()` throws there | `src/state/editorSession.ts` |
| Session-bound commands | `EditorSession::access` refuses a write from an old session with "Journal session changed" | `src-tauri/src/commands/entries.rs:40-48` |
| Commands that do not block the window | `async` with `run_editor_command` | `src-tauri/src/commands/mod.rs`; `get_all_tags` in `commands/tags.rs` |
| The editor can be blocked but still "editable" | `inert` on the panel during a load or a move, and on `<main>` during a lock or a restore. A menu in a portal is outside it | `src/components/layout/EditorPanel.tsx:281`; `src/components/layout/MainLayout.tsx:124` |
| Immediate editor focus | TipTap's `commands.focus()` moves the DOM focus one animation frame late; `view.focus()` does not | `src/components/layout/editor-panel/initialEditorFocus.ts` (`focusEditorEnd`) |
| Dropdown pattern | Kobalte `DropdownMenu` with `keepFocusOutside` and an open signal in `ui.ts` | `src/components/layout/HeaderMoreMenu.tsx:24-40` |
| Toolbar key self-heal | `loadPreferences()` adds missing default keys | `src/state/preferences.ts` (`WAS_ALWAYS_VISIBLE` block) |
| Toolbar item `headings` exists | It is the H1-H3 format picker, so the new key needs another name | `src/state/preferences.ts` (`ToolbarItemKey`) |
| Writing tab needs an unlocked journal | Other tabs fall back to General when locked | `src/components/overlays/preferences/PreferencesOverlay.tsx:35-43` |
| Free shortcuts | The app uses `Mod` with `[ ] T G F ,`; TipTap headings use `Mod+Alt+digit` | `src/lib/keyboard-shortcuts.ts:10-25` |

### Hard constraints

1. Heading text is encrypted in the journal and never in `localStorage`, `config.json` or a log line — headings can show private topics, and the project promises no plaintext journal content on disk.
2. Every new encrypted column is added to `rotate.rs`, to the snapshot verifier and to the tests of both — if one is missing, a key replacement makes the headings unreadable, or a corrupt backup shows as checked.
3. v16 removes the `min_reader_version` marker, in the migration and in `create_schema` — a v15 app can replace the encryption key and would leave the headings encrypted with the old key.
4. Do not use `Ctrl+Alt+digit` — AltGr sends `Ctrl+Alt` on German and other layouts, so typing a character would insert a heading.
5. Do not change the blank-entry logic (`useEditorEmptyCheck.ts`, `delete_entry_if_empty_inner`) — it decides which entries are deleted.
6. No `git commit` without an explicit request from the maintainer. Each `Commit:` step below is a proposed message and scope. No agent attribution.
7. No personal data of the user (name, address, screenshots) in tracked files — the repository is public.

## Goal

Importing Markdown into an entry with content no longer adds a line. A user can define a list of headings for a journal and insert one heading, or all of them, from the toolbar or with a shortcut. The list is encrypted, survives lock, key replacement and restore, and works on every platform.

## Scope

- Remove the separator line from Import Markdown.
- Correct the safety claims in `website/docs-src/09-backups.md`.
- Schema v16 with the table `entry_templates`, the core functions, the command group `templates` and the wrappers.
- Preferences → Writing → "Daily headings", a toolbar dropdown, and `Mod+1`…`Mod+9`.
- 10 locales, user docs, agent docs, the settings ADR, tests, one E2E path.

## Non-Goals

- Rich templates, several templates, or headings that appear automatically.
- Heading list in the JSON, Markdown or PDF export, or in the JSON import.
- Insert Markdown at the cursor.
- Any change to the backup engine other than the verifier column.
- A heading level setting. The headings are H2.

## Assumptions

- WebView2, WKWebView and WebKitGTK deliver `Mod+digit` to the page. **Not tested.** Task 2.1 tests WebView2. The toolbar dropdown covers a platform that does not.
- 20 headings with at most 200 characters each are enough. The limits protect the IPC boundary and the menu size.
- The table keeps `kind` and `position` so that parked rich templates need no new table. Phase 1 writes at most one row with `kind = 'heading_list'`.

## Open Questions

None.

## Milestones

### Milestone 1: Quick Fixes (TODO-0171)

- Status: COMPLETED
- Purpose: Deliver the small fixes that do not need the schema change. They can ship in an earlier release.
- Exit Criteria: Import appends without a rule, the backup docs agree with the code, and `bun run test:run` passes.

#### Task 1.1: Append imported Markdown without a separator

- Status: COMPLETED
- Depends On: none
- Objective: Importing into an entry with content adds the Markdown at the end, with no horizontal rule.
- Steps:
  1. In `EditorPanel.integration.test.tsx`, make the mock chain record its calls. Add the test `import-markdown: appends to a non-empty entry without a horizontal rule`: it checks that the imported HTML is inserted at the end and that `setHorizontalRule` is not called. See it fail.
  2. In `src/components/layout/EditorPanel.tsx:273`, remove `setHorizontalRule()` from the chain. Update the comment above it.
  3. Check with a real TipTap editor in a unit test that an append after a paragraph and after a list starts a new top-level block, and that existing text does not change. If `insertContent` merges the text, insert at `doc.content.size` with `insertContentAt`.
  4. Correct the sentence about the separator in `website/docs-src/01-writing-entries.md:239`. A rule that is in the Markdown file itself stays.
  5. Commit: `fix: append imported Markdown without a separator line`.
- Validation: `bun run test:run src/components/layout/EditorPanel.integration.test.tsx`; the named test fails before step 2 and passes after it.
- Notes: None

#### Task 1.2: Correct the backup safety claims

- Status: COMPLETED
- Depends On: none
- Objective: `09-backups.md` says which snapshots block their action and which do not.
- Steps:
  1. Read the behavior in `src-tauri/src/commands/backup_triggers.rs` (`snapshot_blocking`), `src-tauri/src/commands/auth/auth_rotate.rs` (`take_rotation_snapshot`) and `crates/mini-diarium-core/src/backup/restore.rs`.
  2. In the trigger table, add the snapshots before an encryption-key replacement and before a whole-journal restore.
  3. Replace the paragraph "The pre-migration snapshot is the one exception": migration, key replacement and whole-journal restore are refused without a snapshot. Reset, import, auth-method removal and journal move continue, and the failure is recorded.
  4. Run `bun run website:build-static` (PowerShell tool).
  5. Commit: `docs: correct which backups block their action`.
- Validation: Compare each sentence with the code from step 1. `git diff --stat website/` lists only the two changed docs pages and the generated files that follow from them.
- Notes: The stored failure is visible in the Backups panel; confirm this for the destructive triggers before you write it.

### Milestone 2: Encrypted Storage (TODO-0172)

- Status: COMPLETED
- Purpose: Store the heading list safely before any UI uses it.
- Exit Criteria: `cargo test --workspace` and clippy pass, v15 journals migrate, and the wrappers return and save a list.

#### Task 2.1: Test Mod+digit in the real window

- Status: COMPLETED
- Depends On: none
- Objective: Know whether WebView2 gives `Ctrl+1` to the page.
- Steps:
  1. Start the dev app with the `tauri-agent-dev` skill.
  2. Add a temporary `keydown` listener through the browser console and press `Ctrl+1` with a real operating-system key event. A synthetic CDP key event does not prove that the host passes the key.
  3. Record `e.code`, `e.ctrlKey` and whether the page or the window reacts.
  4. Ask the maintainer to do the same check on macOS and Linux when a machine is available. Do not wait for it.
- Validation: The result for WebView2 is in `Notes`. Untested platforms are named there.
- Notes: A negative result changes Task 3.5 and the docs only. Write a decision entry in that case.

#### Task 2.2: Add schema v16

- Status: COMPLETED
- Depends On: none
- Objective: New and migrated journals have the same `entry_templates` table and no `min_reader_version` marker.
- Steps:
  1. Add `migrations/v15_to_v16.rs` after the pattern of `v14_to_v15.rs`. In one `run_migration_transaction`: create the table with `CREATE TABLE IF NOT EXISTS` (as in `v13_to_v14.rs`), delete the marker, set the version to 16. Columns: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `kind TEXT NOT NULL`, `name_encrypted BLOB`, `body_encrypted BLOB NOT NULL`, `position INTEGER NOT NULL DEFAULT 0`, `created_at TEXT NOT NULL`, `updated_at TEXT NOT NULL`.
  2. Register it in `PENDING_STEPS` (13 steps) and update the module comments in `migrations/mod.rs`.
  3. Add the same table to `create_schema` (`create.rs`) and update the marker comment there.
  4. Set `SCHEMA_VERSION` to 16. Update the literal assertions in `schema/mod.rs`, `legacy.rs` and `migrations/mod.rs`. For the `v14_to_v15.rs` tests, check whether they run one step (stays 15) or `apply_pending` (becomes 16).
  5. Follow the checklist in `compat.rs`: update the module doc, `MARKER_DECIDED_FOR_SCHEMA_VERSION = 16`, and the reason at `EXPECTED_MARKER`. Two tests there roll a journal back to v14 (`test_fresh_and_migrated_journals_agree_on_the_marker` and `test_a_v14_reader_refuses_fresh_and_migrated_v15_journals`). Both must also drop `entry_templates`, so that they start from a real v14 schema.
  6. Add the tests `test_migrate_v15_to_v16_creates_entry_templates`, `test_fresh_and_migrated_entry_templates_have_the_same_columns` and `test_a_v15_reader_refuses_v16_journals`.
- Validation: `cargo test --manifest-path crates/mini-diarium-core/Cargo.toml schema`; the three tests exist by name.
- Notes: Existing open paths already take a pre-migration snapshot. No new code is needed for it. Tests in `auth/rotate_tests.rs`, `db/schema/open.rs` and `backup/restore.rs` also lower the version of a journal that has the current tables. `IF NOT EXISTS` keeps them valid.

#### Task 2.3: Add the core functions

- Status: COMPLETED
- Depends On: 2.2
- Objective: `get_daily_headings(db) -> Vec<String>` and `set_daily_headings(db, &[String]) -> Vec<String>` work through the façade.
- Steps:
  1. Add `db/queries/templates.rs`. Store one row with `kind = 'heading_list'` and an encrypted JSON body `{ "v": 1, "headings": [...] }`. No row means an empty list.
  2. `set_daily_headings` checks the input before it writes: trim each heading, refuse an empty heading, a control character or line break, more than 20 headings, or more than 200 characters. Count characters, not bytes. Return the stored list.
  3. Replace the row in one `with_write_transaction`. An empty list deletes the row.
  4. An unknown body version or a damaged body is an error, not an empty list. Otherwise the next save replaces data that the app cannot read. Error texts contain no heading text.
  5. Re-export both functions and the two limits from `db/mod.rs`. Document them in `crates/mini-diarium-core/API.md`.
  6. Tests: round trip with order, duplicates and non-Latin text; empty list deletes the row; each limit; the stored bytes do not contain the heading text; an unknown version returns an error and keeps the row.
- Validation: `cargo test --manifest-path crates/mini-diarium-core/Cargo.toml templates`
- Notes: None

#### Task 2.4: Cover key rotation and snapshot verification

- Status: COMPLETED
- Depends On: 2.3
- Objective: A key replacement encrypts the headings again, and "Check" finds a corrupt heading list.
- Steps:
  1. Add `reencrypt_templates` to `rotate_master_key` for `name_encrypted` (nullable) and `body_encrypted`. Update the module table and its schema version in `rotate.rs`.
  2. In `backup/store.rs`, verify both columns when the table exists. Update the doc table above `verify_key_decrypts`.
  3. In `rotate_tests.rs`, add headings to `full_journal` and `body_encrypted` to `all_ciphertexts`. Check that the list is the same after the rotation. Set `name_encrypted` with SQL in the fixture, because phase 1 never writes it.
  4. In `store.rs`, add both columns to `test_verification_checks_every_encrypted_column`.
  5. Add a test that a whole-journal restore brings back the heading list of the snapshot.
- Validation: `cargo test --manifest-path crates/mini-diarium-core/Cargo.toml`. The extended tests fail when you remove the new production line for each column.
- Notes: None

#### Task 2.5: Add the command group and the wrappers

- Status: COMPLETED
- Depends On: 2.3
- Objective: The frontend can read and save the list over IPC.
- Steps:
  1. Add `src-tauri/src/commands/templates.rs` with `get_daily_headings` and `set_daily_headings`. Make both `async` and run them through `run_editor_command`, so that a running search does not block the window. `get_daily_headings` uses `with_unlocked_db`, as `get_all_tags` does. `set_daily_headings` takes `session: EditorSession` and uses `EditorSession::access`, as `save_entry` does. Register them in `src-tauri/src/lib.rs` and in `commands/mod.rs`.
  2. Test the inner functions on a locked and an unlocked `DiaryState`. Add `test_set_daily_headings_refuses_an_old_session`: the write is refused and the list of the open journal does not change.
  3. Add `src/lib/tauri/templates.ts` with `getDailyHeadings()` and `setDailyHeadings(session, headings)`, its test, and the export in `index.ts`.
  4. Map the new error texts in `src/lib/errors.ts` with a test for each. Check how "Journal session changed" is shown.
  5. Commit: `feat: store an encrypted heading list per journal (schema v16)` (Tasks 2.2 to 2.5).
- Validation: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `bun run type-check`, `bun run test:run src/lib/tauri src/lib/errors.test.ts`
- Notes: Check if command permissions in `src-tauri/capabilities/` need a change. The `tags` commands are the reference.

### Milestone 3: User Interface (TODO-0172)

- Status: COMPLETED
- Purpose: Let the user define and insert headings.
- Exit Criteria: Type-check, lint, locale validation and frontend tests pass, and the full path works in the dev app.

#### Task 3.1: Add the session state

- Status: COMPLETED
- Depends On: 2.5
- Objective: The heading list is available after unlock and gone after lock.
- Steps:
  1. Add `src/state/templates.ts` with `dailyHeadings`, `loadDailyHeadings`, `saveDailyHeadings` and `resetTemplatesState`. Use a token as in `src/state/tags.ts`, so that a late reply from an old session is dropped.
  2. `saveDailyHeadings(session, headings)` gets the session that the caller captured, and never reads a new one after an `await`. Run saves one after the other, so that the last edit wins. On an error, keep the last stored list in the state. Drop the reply of a save from an old session.
  3. `loadDailyHeadings` catches its own errors and never rejects. It logs an error without heading text. It does not call `captureEditorSession()`, because no session is published during a restore refresh.
  4. Add the load to the `Promise.allSettled` list in `prepareUnlockedSession()` (`src/state/auth.ts`).
  5. Add the reset to `resetSessionState()`. Add reset and load to `refreshAfterRestore()` (`src/state/session.ts`). A rejection there locks the journal after a successful restore.
  6. Tests: load after unlock, cleared on lock, late reply dropped, two fast saves keep the last one, reload after a restore, and a failed load after a restore keeps the journal unlocked.
- Validation: `bun run test:run src/state`
- Notes: `refreshAuthState()` sets `unlocked` without `prepareUnlockedSession()`. Load the list in that path too, or prove that it cannot start a session.

#### Task 3.2: Add the insert logic

- Status: COMPLETED
- Depends On: none
- Objective: `insertDailyHeading(editor, text)` and `insertAllDailyHeadings(editor, texts)` follow the insert rules.
- Steps:
  1. Add `src/lib/daily-headings.ts`. Build the nodes with the schema (plain text, H2), never with an HTML string.
  2. Find the top-level block at the end of the selection. Replace it only if it is an empty paragraph. Otherwise insert after it. Handle a selected image and a gap cursor.
  3. Use one transaction per action, so that one undo removes it. Focus the editor with `view.focus()` in the same step, not with TipTap's `commands.focus()`, and scroll the cursor into view.
  4. Return without a change if the editor is destroyed, not editable, or inside an `inert` element (`view.dom.closest('[inert]')`). The editor is `inert` while an entry loads or the journal locks, and the toolbar menu is outside that area.
  5. Test with a real TipTap editor, as in `extensions/AttachmentRef.test.ts`: empty document, empty paragraph, middle of a paragraph, inside a list, inside a blockquote, selected text stays, selected image stays, "Insert all" order and cursor, text such as `<b>` stays text, one undo, read-only editor, editor in an `inert` element, focus is in the editor directly after the call.
- Validation: `bun run test:run src/lib/daily-headings.test.ts`
- Notes: A list item can contain an empty paragraph. It is not a top-level block, so it is not replaced.

#### Task 3.3: Add the Preferences section and all locale keys

- Status: COMPLETED
- Depends On: 3.1
- Objective: A user can add, edit, remove and reorder headings in Preferences → Writing.
- Steps:
  1. Add `PreferencesDailyHeadingsSection.tsx` and show it in `PreferencesWritingTab.tsx`. One text field per heading, buttons for up, down and remove, and "Add heading". Show the shortcut next to the first nine. Say that the list belongs to this journal.
  2. Keep a local draft. Save a text on `change` (blur or Enter), and save a move or a removal at once. An empty new row stays local until it has text.
  3. When the dialog closes with an unsaved text and the journal is still unlocked, save it. Capture the session with `captureEditorSession()` when the section mounts, and pass it to each save. After a lock or a journal switch, do not save. The session check in the backend refuses a late save.
  4. Disable "Add heading" at 20 headings and limit the field to 200 characters. Show a save error through `mapTauriError()`.
  5. Add all new keys of Tasks 3.3 to 3.5 to `en.ts` and the 9 JSON locales.
  6. Tests: add, edit, remove, reorder, limits, failed save, close with an unsaved text, no save after a lock.
- Validation: `bun run test:run src/components/overlays/preferences`, `bun run validate:locales`, `bun run type-check`
- Notes: Test IDs: `daily-headings-input`, `daily-headings-add`.

#### Task 3.4: Add the toolbar dropdown

- Status: COMPLETED
- Depends On: 3.1, 3.2, 3.3
- Objective: A toolbar button opens a menu with each heading and "Insert all".
- Steps:
  1. Add the `ToolbarItemKey` `dailyHeadings` to `DEFAULT_TOOLBAR_ITEMS` (enabled) and to `ITEM_LABELS`. Existing preference lists get it through `loadPreferences()`.
  2. Add the case to `EditorToolbar.tsx` with the Kobalte `DropdownMenu` pattern from `HeaderMoreMenu.tsx`. Show the shortcut next to the first nine headings.
  3. Add `isDailyHeadingsMenuOpen` to `src/state/ui.ts`, to `isAnyOverlayOpen()` and to `resetUiState()`. Clear it when the toolbar unmounts, as for the link dialog.
  4. After an insert the focus must be in the editor, not on the trigger. `keepFocusOutside` covers this only if the editor already has the focus when the menu closes. The `view.focus()` call of Task 3.2 gives it the focus in time, but the focus trap of the open menu can take it back; test it in the real window.
  5. With an empty list, show one item that opens Preferences.
  6. The menu cannot open or insert on a locked entry, also with the keyboard. The toolbar blocks only the pointer (`pointer-events-none`).
  7. Tests: one heading, "Insert all", empty list, locked entry, old preference list gets the new key.
- Validation: `bun run test:run src/components/editor/EditorToolbar.test.tsx src/state`
- Notes: Test IDs: `daily-headings-button`, `daily-headings-item`, `daily-headings-insert-all`.

#### Task 3.5: Add the shortcuts

- Status: COMPLETED
- Depends On: 2.1, 3.1, 3.2
- Objective: `Mod+1`…`Mod+9` insert the heading with that number.
- Steps:
  1. In `src/lib/daily-headings.ts`, keep a reference to the mounted editor. `DiaryEditor.tsx` sets it on creation and clears it on destroy, only if the reference is still its own editor.
  2. In `handleAppShortcut` (`src/lib/keyboard-shortcuts.ts`), match `Digit1`…`Digit9` after the Alt and overlay checks. Ignore Shift and `e.repeat`, so that a held key inserts one heading only.
  3. Act and call `preventDefault()` only if the editor has the focus, is editable, and a heading with that number exists.
  4. Update the shortcut table in the header comment.
  5. Tests: Ctrl and Cmd, AZERTY (`code: 'Digit1'`, `key: '&'`), AltGr, Shift, repeat, open overlay, title field has the focus, locked entry, no heading with that number.
  6. Commit: `feat: insert daily headings from the toolbar and with Mod+1 to Mod+9` (Tasks 3.1 to 3.5).
- Validation: `bun run test:run src/lib/keyboard-shortcuts.test.ts src/lib/daily-headings.test.ts`
- Notes: The numeric keypad (`Numpad1`) is not matched.

### Milestone 4: Docs, End-to-End Check And Final Verification

- Status: COMPLETED
- Purpose: Document the feature, check the complete path and leave only the intended files.
- Exit Criteria: Intermediate artifacts are removed, the `## Pre-flight Checks` list passes, all final verification passes, and the plan status is COMPLETED.

#### Task 4.1: Update the user docs and the agent docs

- Status: COMPLETED
- Depends On: 3.4, 3.5
- Objective: Every document that describes a changed behavior is correct.
- Steps:
  1. User docs in `website/docs-src/`: `01-writing-entries.md` (new section "Daily headings"), `02-navigating.md` (shortcut table), `05-export.md` (the list is not exported), `07-preferences.md` (new section and toolbar list; the docs count 17 controls but the code has 19, so correct the list), `09-backups.md` (a whole-journal restore brings back the headings of the snapshot; "Check" covers them). Update the `updated:` dates.
  2. Run `bun run website:build-static` (PowerShell tool).
  3. `SECURITY.md` § Entry encryption: name the heading list as encrypted.
  4. `docs/decisions/2026-05-settings-storage-taxonomy.md`: add the table to the inventory, and record the reason for a table instead of `db_settings` (its values are plain text) or `config.json`.
  5. `docs/decisions/2026-09-schema-forward-compatibility.md`: record the v16 marker decision if the ADR lists decisions per version.
  6. Agent docs: root `CLAUDE.md` (Command Registry: `templates`), `src-tauri/CLAUDE.md` (Gotcha #1 and the migration range), `src/CLAUDE.md` (test ID table).
  7. `CHANGELOG.md` under `## [Unreleased]`: Added "Daily headings", Fixed "Import Markdown", Changed "Journal schema v16" (older versions refuse the journal; update every computer that shares it).
- Validation: `grep -rn "17 controls\|horizontal rule separator\|schema is v15" website/docs-src CLAUDE.md src-tauri/CLAUDE.md src/CLAUDE.md` prints nothing and exits 1.
- Notes: User text follows `docs/best-practices/WRITING_STYLE.md`.

#### Task 4.2: Add the E2E path

- Status: COMPLETED
- Depends On: 3.4, 3.5
- Objective: The complete path works in the real binary.
- Steps:
  1. Add `e2e/specs/daily-headings.spec.ts` with the helpers of `multi-entry.spec.ts`: define two headings in Preferences, insert the second one from the toolbar, type under it, lock, unlock, and check the entry and the list.
  2. Follow `e2e/CLAUDE.md` for mode, viewport and dates. Wait for the app with `connectToApp()`, not with a fixed pause. Do not use a date that another spec uses.
- Validation: `bun run test:e2e:local`
- Notes: Run it alone. Other builds at the same time can cause timeouts.

#### Task 4.3: Check in the real window

- Status: COMPLETED
- Depends On: 3.4, 3.5
- Objective: Focus, keys and layout are correct in WebView2.
- Steps:
  1. With the `tauri-agent-dev` skill and a synthetic journal: insert with the mouse, with the menu by keyboard, and with `Ctrl+1`. Continue to type without a click each time.
  2. Migrate a copy of a v15 journal. Replace the encryption key and check the headings.
  3. Check a narrow window, light and dark theme, and a long German heading.
- Validation: The result of each step is in `Notes`.
- Notes: Never use a real journal for this test.

#### Task 4.4: Cleanup Intermediate Artifacts

- Status: COMPLETED
- Depends On: 1.1, 1.2, 4.1, 4.2, 4.3
- Objective: Only intended files remain, and the TODO items are closed.
- Steps:
  1. Inspect `git status --short`. Remove temporary listeners, logs, test journals, screenshots and dev sessions of this work.
  2. Archive TODO-0171 and TODO-0172 with the `todo-manager` skill.
  3. Commit: `docs: document daily headings and close TODO-0171 and TODO-0172`.
- Validation: `git diff --stat` lists only intended files.
- Notes: Do not remove user-provided files or unrelated worktree changes.

#### Task 4.5: Final Verification

- Status: COMPLETED
- Depends On: 4.4
- Objective: The complete change passes after the cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Do the checks in `## Final Verification`.
  3. Fix failures and run again, or record the blocker.
- Validation: All pre-flight items pass.
- Notes: The maintainer informs the user who asked for the feature when a release has it.

## Project Gates

- The maintainer approves this plan before the implementation starts.
- The maintainer asks for each commit and push. Without a request, give only the proposed message.
- Stop and ask if a test shows that an insert changes or removes existing text.
- Report with the summary template in `docs/best-practices/POST_TASK_BEST_PRACTICES.md`.

## Pre-flight Checks

- [x] `bun run pre-commit`
- [x] `cargo test --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `bun run validate:locales`
- [x] `bun run build`
- [x] `bun run test:e2e:local` (3 of 6 full runs pass; the other 3 fail in existing specs, see DEC-005)
- [x] `bun run website:build-static` changes no file on a second run, except the date stamps in `website/sitemap.xml`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

### DEC-001 — A table for the heading list

- Date: 2026-12-14
- Task: 2.2
- Decision: Store the list in a new encrypted table `entry_templates`, not in `db_settings`.
- Rationale: `db_settings` values are plain text. A separate table shows its content in the schema and can hold rich templates later.

### DEC-002 — The heading list waits for a successful load

- Date: 2026-12-15
- Task: 3.3
- Decision: The state has a status (loading, ready, failed). Preferences shows the editable list only when the status is ready, and a message when the load failed.
- Rationale: After a failed load the state list is empty. An edit of that empty list would replace the stored headings.

### DEC-003 — Menu items cancel the default action of Enter and Space

- Date: 2026-12-15
- Task: 3.4
- Decision: The heading items call preventDefault on the key that selects them.
- Rationale: Kobalte selects on keydown and the insert moves the focus at once, so the same key press added an empty line in the editor. Found in the real window.

### DEC-004 — Fixes from the independent review

- Date: 2026-12-15
- Task: 4.5
- Decision: The Preferences field also replaces U+2028 and U+2029, the initial list is read without tracking, and the internal docs name all three blocking snapshots. The 200-character limit of the text field stays at maxlength.
- Rationale: A review by Gemini 4 Neon found no high-severity problem. maxlength counts UTF-16 units, so it is stricter than the core for emoji and never accepts a heading that the core refuses.

### DEC-005 — Existing E2E races go to TODO-0180

- Date: 2026-12-15
- Task: 4.5
- Decision: Three of six full E2E runs failed, each in one existing spec (search twice, diary-workflow once). The two races are recorded as TODO-0180 and not fixed here.
- Rationale: The search failures stop before the unlock screen, and the diary-workflow failure is a click during the sidebar animation. Neither runs code of this plan. The daily-headings spec passed in all six runs.

## Final Verification

- Task 4.2 proves the path: define, insert, type, lock, unlock.
- Task 4.3 proves focus, keys, migration and key replacement in the real window.
- Read the final diff once for heading text in logs, `localStorage` or error messages. There must be none.

## Approval Gate

Approved by the maintainer on 2026-12-15.

## Plan Self-Check

```
$ python .claude/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-14-daily-headings-and-markdown-import-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-12-15, after the plan was updated for `eea081d4`.

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
