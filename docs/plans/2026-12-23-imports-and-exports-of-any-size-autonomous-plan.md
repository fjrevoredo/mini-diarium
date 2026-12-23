# Autonomous plan v1

```json
{
  "goal": "Implement TODO-0193 for all formats: every built-in and plugin import and every JSON, Markdown and plugin export in Fenmark handles one entry at a time, with progress, Cancel and an all-or-nothing result, so that the size of the journal or file is not limited by memory or by an operation count",
  "limits": "Design source: docs/explorations/2026-12-23-large-plugin-imports.md with D1 to D5. Out of scope: PDF and print_entries (TODO-0195), the editor's Markdown file import, attachment contents in JSON (TODO-0135), export filters (TODO-0164), the toolittle importer (TODO-0191), the CRAP script (TODO-0194), and publishing in the plugin repository. Obey CLAUDE.md files, docs/best-practices and the security-stance skill: no network, no plaintext journal content, keys or passwords in logs, errors, temporary import files or the database outside encryption. The user-selected export target and its temporary file are the only plaintext output. No schema migration. No change to PHILOSOPHY.md. Never weaken or skip a test to pass, and do not change ci/crap-baseline.json. Use throwaway journals only; never open or change a real journal or the app data folder of the user. No subagents and no parallel test suites. A new dependency needs a decide entry with the reason and the alternative; if package-lock or Cargo.lock changes, follow the repo rules. Risks and fallbacks: (1) if WRITER cannot release the journal within its bound, hold WRITER, do not start SCRIPTIN, and keep the operation limit, because removing it without a working cancel can leave the key in memory; (2) if edits cannot be blocked safely during an export, detect a changed journal and stop with an error; (3) if a stalled journal write or a running snapshot delays a lock, document it, do not promise more; (4) if one built-in format cannot stream, keep its result and limit, record it, continue with the others; (5) if the real app cannot be driven, continue with other tasks and hold the affected task with kind access. Each task leaves a working app, so the work can stop after any passed task.",
  "authority": "The user approved D1 to D5 on 2026-12-23, asked for a review of this plan, and then said 'then you can implement it' on the same day. That covers reversible local edits, builds and tests in D:/Repos/mini-diarium and temporary files outside it. The user did not allow commits for this work: leave all changes uncommitted until the user asks. Not covered: push, pull request, release, website deployment, publishing, any change to another repository or to remote services.",
  "final_check": "First archive TODO-0193 with the todo-manager rules, update the status of the exploration and remove own temporary files. After that last edit: map every rule of the exploration (Import and lock, script functions, exports, other rules, D1, D2, D4, D5) to code and to a named test that exists and ran; run bun run pre-commit and bun run test:e2e:local once more, with the same TODO-0194 rule as E2E; in the release build import and export a generated journal of about 300 MB with pictures, compare entry count, dates, titles, text and picture bytes after a round trip, and cancel one import and one export with no change left behind; confirm that git status shows only intended files. Report open limits, and that nothing was pushed or released",
  "tasks": {
    "ADR": {
      "needs": [],
      "result": "docs/decisions/ has a record for imports and exports of any size, linked from root CLAUDE.md: job states (admitted, running, committing, ended), the order cancel, close admission, drain editor, take journal; lock order backup_ops then db; the exception to 'no file I/O inside a core write unit'; the point after which Cancel is too late; one table with a number and a reason for each limit (one line, read(n), one JSON text, one entry, all pictures of one entry, picture width/height/pixels, queue bytes, total input of legacy scripts, disk reserve)",
      "check": "Every rule of 'Import and lock', 'Rules for script functions', 'Rules for exports' and 'Other rules' in the exploration maps to a line of the record or to a named task here. No limit is without a number. 20 MB stays the limit for one picture or attachment"
    },
    "JOBS": {
      "needs": [
        "ADR"
      ],
      "result": "One coordinator for imports and exports, independent of the db mutex. It admits one job at a time, bound to its session before work is scheduled. Every lock, switch, remove and close path (backend: OS auto-lock, lock_diary, switch_journal, remove_journal, change_diary_directory, reset_diary, restore_backup, finish_journal_recovery, exit::try_close, background-task-failed lock; frontend: flushForLock, switchJournal, and the restore, move and reset flows that run while the journal is open) closes admission and cancels before it waits for backup_ops or db, or drains the editor. Admission opens again after every path that installs an open connection (perform_unlock, unlock_diary_auto, create_diary, create_diary_auto, restore_backup) or after a failed or refused lock, switch or close",
      "check": "Rust tests with barriers: (1) a job that holds db and never ends is cancelled by each backend path, and the connection is gone within a stated bound; (2) a job queued before a lock and scheduled after it does not run, also when another journal was opened meanwhile; (3) a second job is refused; (4) after a refused close a new job is admitted. Vitest proves the frontend sends cancel before the cleanup callbacks in lock and switch. Tests 1 and 2 fail when the cancel-first call is removed. Test 1 includes move, reset, restore and recovery. Admission is open after each path that installs a connection"
    },
    "WRITER": {
      "needs": [
        "JOBS"
      ],
      "result": "Import runs with a reading thread (no key, no connection) and a storing thread, joined by a queue limited by bytes. The storing thread owns one transaction, polls cancel while it waits, and commits only after an explicit success message. The present parsers feed the queue, so behaviour for users is unchanged. The pre-import snapshot stays. The storing thread releases db before it joins the reading thread",
      "check": "Tests: parser error, parser panic, dropped queue, store error with a full queue, and Cancel each leave entry, image and tag counts unchanged and both threads ended; a reader blocked forever does not delay release of db beyond the poll bound; Cancel after the commit reports success with the right count; the journal can be written directly after a roll back. A panic of the storing thread still locks the journal as today; a panic of the reading thread rolls back, gives an error, and the journal stays open and usable"
    },
    "WINDOW": {
      "needs": [
        "JOBS"
      ],
      "result": "No synchronous Tauri command on the window thread waits for the db mutex, for backup_ops, or for a second SQLite connection to the open journal while a job can hold them: lock_diary, switch_journal, remove_journal, change_diary_directory, reset_diary, peek_auth_slot_types, list_auth_methods, can_replace_password_with_key_file, list_backups_unauthenticated, set_user_backups_enabled, list_custom_fonts and the commands reachable from the Preferences menu and shortcut. Commands that move off the thread keep their session checks and their ordering",
      "check": "An inventory of all synchronous commands that take state.db or state.backup_ops or open the journal file directly, each with 'moved', 'cannot run during a job' plus the reason, or 'fails fast'. A test proves that the moved commands keep their session checks. The check in the real app is part of IMPUI"
    },
    "IMPUI": {
      "needs": [
        "WRITER",
        "WINDOW"
      ],
      "result": "The import window shows progress (bytes read of the total, entries stored) and a Cancel button, says before the start that a lock cancels the import, and after a cancel says that nothing was imported. After a lock that cancelled an import, the unlock screen says so. Text exists in all locales. Progress messages contain no journal text and no path",
      "check": "Vitest for progress, Cancel, late Cancel (shows success), error and the unlock notice; validate:locales; real app run of a long import that is cancelled by the button and by a lock, with entry count unchanged in both cases. In the real app (tauri-agent-dev skill, throwaway journal) the window repaints and Ctrl+, , lock and Cancel answer while the import holds the journal. The unlock notice appears after a manual, idle or focus-loss lock and after an OS lock that cancelled an import, and does not appear when no import ran"
    },
    "PICLIMIT": {
      "needs": [
        "ADR"
      ],
      "result": "Fenmark reads width and height of a picture and refuses it above the limits before the full decode, on every path that stores pictures. Ordinary camera and panorama pictures still pass; the limits and their reason are in the ADR",
      "check": "A small file that declares very large dimensions is refused with little memory (measured peak), for each supported format whose header allows it; the header check accepts the exact limit and refuses limit + 1; a realistic camera and a panorama picture pass the full decode and thumbnail; the existing picture tests still pass; pictures already stored still open"
    },
    "PICS": {
      "needs": [
        "WRITER",
        "PICLIMIT",
        "IMPUI"
      ],
      "result": "D4: an entry with a picture that cannot be read stops the import, and the message names the entry number, its date and the picture number, translated. The window then offers a second try that leaves out only unreadable pictures, puts a visible note at their place and lists every omission. Only input errors qualify; database, encryption, disk and cancel errors always stop",
      "check": "Tests with invalid Base64, a wrong type, a damaged file and an over-limit picture: first try stores nothing and names the right position; second try stores all entries, keeps valid pictures of the same entry, and reports each omission. An injected database error in the second try rolls back everything. Error text and logs contain no journal content. The stored entry HTML contains the note at the place of each omitted picture, also after sanitizing. Vitest for the second try and its list; validate:locales"
    },
    "BUILTIN": {
      "needs": [
        "WRITER",
        "PICLIMIT"
      ],
      "result": "Mini Diary JSON (list format and the older format with dates as keys), Day One JSON, Day One TXT and jrnl JSON read the file in parts and hand over one entry at a time. The 100 MB file limit is gone for them. All limits apply while reading. If a format cannot be read in parts without a change of result (for example key order or a header after the entries), keep the result and record the exact memory cost",
      "check": "Differential test against the parsers of commit 5780f062 for all existing fixtures plus generated files: same entries, order, dates, titles, text, skipped count and errors with the same entry number. Trailing garbage, a cut file, a duplicate or late header, a BOM, and an umlaut across a read boundary behave as decided. For the older Mini Diary format with dates as keys, file order replaces the sorted key order: same set of entries, and same order when the keys are sorted. A file of over 100 MB imports for each format that reads in parts; an exception under fallback (4) keeps its documented limit and memory cost. One over-limit text is refused without reading all of it into memory"
    },
    "SCRIPTIN": {
      "needs": [
        "WRITER",
        "IMPUI",
        "PICLIMIT",
        "DISK"
      ],
      "result": "D1 for import scripts: parse() without a parameter uses read_line(), read(n) and add_entry(entry), without the operation limit and the 100 MB limit. parse(content) keeps its result and the 100 MB limit, but also loses the operation limit. If both exist, the new form runs. add_entry plus a returned list is an error. Host errors and Cancel cannot be caught by a script, and their original error reaches the user. All other sandbox limits stay. validate.rs and src/lib/plugin-errors.ts know the new form. Export scripts share the engine and the validator, and keep the 1,000,000 operation limit and format_entries with one parameter until SCRIPTOUT",
      "check": "Tests: existing script fixtures give the same entries as before; an endless loop, with and without callbacks and inside try, ends by Cancel and by lock within the bound; try/catch around add_entry with a bad date cannot continue; a line and an n over the limit are refused without a large allocation; read(n) never cuts a character and rejects invalid UTF-8 clearly; both-forms and mixed-return cases. The operation limit is removed only after JOBS and WRITER tests pass. An endless export script still stops at the operation limit"
    },
    "DISK": {
      "needs": [
        "WRITER"
      ],
      "result": "One checker for free disk space. Imports stop with a clear, translated message when free space on the volume of the journal falls below the reserve, checked during the work. Exports can call the same checker. If free space cannot be read, work continues and a normal write error rolls back",
      "check": "Test with an injected free-space source: falls below the reserve during an import (nothing stored); unknown free space does not block"
    },
    "EXPORT": {
      "needs": [
        "JOBS",
        "WINDOW",
        "DISK"
      ],
      "result": "One shared export path, proven first with JSON: takes the journal for one entry at a time, checks the session each time, writes to a private temporary file next to the target, flushes, then renames. Edits are blocked during an export, lock and Cancel are not (D5). The backend, not only the window, refuses changes from the same session, or detects them and stops. ensure_safe_destination no longer accepts a path only because its parent folder or the backups folder does not exist, or because it is relative; every export target and temporary path passes it. The export stops at the disk reserve. The export window shows entries written and Cancel, in all locales",
      "check": "JSON output equals the output of commit 5780f062 for a fixture with tags, attachments, pictures, empty and same-day entries, except the export time. Cancel, lock, free space below the reserve (injected), disk error and write error leave an older target byte-identical and no temporary file. A target equal to the journal, a file of its sidecar set or config.json is refused, also through a different path spelling where the existing guard supports it. A target in a missing subfolder of the backups folder is refused; unknown free space does not block. A date range gives the same entries as 5780f062. Changes attempted during an export to entries, tags, attachments and by restoring entries from a backup cannot give a mixed file. The result imports again and matches"
    },
    "MARKDOWN": {
      "needs": [
        "EXPORT"
      ],
      "result": "Both Markdown exports use the shared path, one entry at a time, with a date-count query for the headings. The assets folder and its files pass ensure_safe_destination, also when assets/ is a link. Assets are written to a temporary folder and moved at the end. Files in assets/ that this export does not write are never deleted. The limit of 'all or nothing' for many files is documented",
      "check": "Text and asset bytes equal the output of commit 5780f062 for the same fixture, for both formats, with one and several entries on a date. Cancel before the final move leaves an older export byte-identical. A failure injected in the middle of the move is reported and leaves no silently mixed result unmentioned. An unrelated file in assets/ survives. A date range gives the same headings and entries as 5780f062. Without assets, neither assets/ nor a temporary folder remains, and Cancel removes the temporary folder. An assets/ link into a protected folder is refused"
    },
    "SCRIPTOUT": {
      "needs": [
        "EXPORT",
        "SCRIPTIN"
      ],
      "result": "D1 for export scripts, which now lose the operation limit: format_entries() without a parameter uses next_entry() and write(text). Entries carry tags and attachment names, types and sizes, never raw bytes. format_entries(entries) keeps its output, has a limit for its total input, and gives a clear error above it. If both forms exist, the new form runs. write plus a returned text is an error. Host errors and Cancel cannot be caught by a script. TODO-0117 is closed only if its acceptance text is met",
      "check": "Existing export fixtures give identical output; new-form script exports a generated journal of over 100 MB; endless write loop ends by Cancel, lock and the disk reserve; total-input limit is refused before the list is built; an entry with tags and an attachment shows the documented fields. Tests for both forms, mixed output, host errors inside try, and a date range"
    },
    "LEGACY": {
      "needs": [
        "MARKDOWN"
      ],
      "result": "The commands export_json and export_markdown and their unused frontend wrappers are removed, or use the shared path if a caller exists. AT-10 in docs/KNOWN_ISSUES.md is updated",
      "check": "Search of src, src-tauri, e2e and scripts shows no caller of a removed name; type-check, clippy and the command registry tests pass"
    },
    "DOCS": {
      "needs": [
        "PICS",
        "BUILTIN",
        "SCRIPTIN",
        "MARKDOWN",
        "SCRIPTOUT",
        "LEGACY"
      ],
      "result": "USER_PLUGIN_GUIDE.md, USER_GUIDE.md, website/docs-src (import, export, plugins) and generated pages, the security-stance skill, API.md, src-tauri/CLAUDE.md, docs/best-practices/TAURI_BEST_PRACTICES.md, SECURITY.md where it describes the sandbox, and CHANGELOG match the behaviour: new functions with one working template each, no promise of 1,000,000 operations, cancel by lock, plaintext temporary file after a crash, Markdown limit. PHILOSOPHY.md is unchanged; a needed change is only proposed",
      "check": "Each template in the guide runs in a test. A search for '1,000,000', '1_000_000', '1000000', 'operation' and '100 MB' in the documentation finds only correct statements. website:build-static run twice gives no second change. Links resolve"
    },
    "MEASURE": {
      "needs": [
        "BUILTIN",
        "SCRIPTIN",
        "MARKDOWN",
        "SCRIPTOUT",
        "PICS"
      ],
      "result": "The exploration has a table with time and peak memory of the final code, release build, for each built-in format, one new-form import and export script, JSON and both Markdown exports, at about 30 MB and 300 MB, text for all, and pictures for each format that carries them",
      "check": "Peak memory at 300 MB is at most 50 MB above the peak at 30 MB for every path that promises one entry at a time; each exception is named with its reason. Store time shows no return of one commit for each entry. Fixtures are generated in a temporary folder and each run is about one minute or less"
    },
    "E2E": {
      "needs": [
        "DOCS",
        "MEASURE"
      ],
      "result": "A new E2E spec in the clean suite covers: import with progress, Cancel with unchanged entry count, lock during an import with the unlock notice, JSON export and import again. The complete local gate is green. New data-testid values are in the table of src/CLAUDE.md",
      "check": "bun run pre-commit and bun run test:e2e:local pass on the final code. A failure is either fixed or shown to exist on 5780f062 with evidence; the known CRAP problem (TODO-0194) counts as known only for functions whose own lines did not change. A run in the real app confirms the import and export windows in light and dark theme with screenshots that were looked at"
    }
  }
}
```

## Ledger
- {"action": "start", "id": "ADR", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:15:51+00:00"}
- {"action": "pass", "evidence": "docs/decisions/2026-12-imports-exports-any-size.md written and linked from CLAUDE.md; each rule of the exploration is in it or in a named task; limits table complete with 20 MB unchanged", "id": "ADR", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:17:25+00:00"}
- {"action": "start", "id": "JOBS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:17:25+00:00"}
- {"action": "pass", "evidence": "Rust: commands::jobs, os-lock, recovery tests: 10 of them fail when close() does not cancel; app crate 473 passed, clippy clean. Vitest state/jobs.test.ts proves cancel before cleanup in lock and switch; 253 overlay/state tests pass", "id": "JOBS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:24:22+00:00"}
- {"action": "start", "id": "WRITER", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:24:22+00:00"}
- {"action": "pass", "evidence": "Core pipeline (crates/mini-diarium-core/src/import/{reader,pipeline}.rs) and app side (commands/plugin.rs run_import_plugin_inner) done. cargo test --workspace: core 837, app 472, crypto 57 passed; clippy -D warnings clean. Named tests in import/pipeline/tests.rs cover parser error, panic, full queue + store error, cancel, hung reader, late cancel; plugin.rs tests cover session change, lock before/during import; run_blocking_or_lock tests cover the storing-thread panic", "id": "WRITER", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:31:38+00:00"}
- {"action": "start", "id": "WINDOW", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:31:38+00:00"}
- {"action": "pass", "evidence": "38 commands moved off the window thread (run_blocking / run_editor_command / new run_journal_command with JournalRef); inventory table in the ADR 'The window thread', built with a call-graph script over all sync commands. Test jobs::a_command_that_waited_for_a_job_does_not_run_in_another_journal proves the session check. App tests 472 of 473 passed in the full run; removal_deletes_waiting_backups_only_after_consent failed once (folder delete under load), then passed 3 of 3; watched in later runs. clippy clean", "id": "WINDOW", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:35:42+00:00"}
- {"action": "start", "id": "PICLIMIT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:35:43+00:00"}
- {"action": "pass", "evidence": "storage.rs check_image_dimensions before the decode, in upsert_image (the only path that stores pictures). Tests: exact limit and limit+1 for PNG/BMP/GIF/JPEG, WebP over area, 60000x60000 refused for a file under 2 KB, stored picture above the limit stays usable. Measured release peak: 108 MP JPEG 328 MB passes, 16000x3900 panorama 190 MB passes, declared 60000x60000 refused with 3 KB. Core 841 tests passed", "id": "PICLIMIT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:39:30+00:00"}
- {"action": "start", "id": "DISK", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:39:30+00:00"}
- {"action": "decide", "alternative": "fs4 or fs2: a new crate in the lock file. libc: needs unsafe code", "basis": "Cargo.lock, rustix::fs::statvfs", "choice": "rustix (statvfs) as a direct Unix dependency of mini-diarium-core; Windows uses windows-sys, already a dependency", "id": "DISK", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "rationale": "std has no free-space call. rustix 1.1.4 is already in Cargo.lock through tempfile and others, and has a safe API", "revisit": "if rustix leaves the lock file through its other users", "time": "2026-12-23T18:39:58+00:00"}
- {"action": "pass", "evidence": "disk.rs DiskGuard used by ImportRun::store before each entry; tests disk::tests (4) with real and injected source, pipeline a_disk_that_becomes_full_changes_nothing; unknown space does not block. The translated text errors.transfer.diskSpace is added with IMPUI in the same edit. Unix branch checked against the rustix 1.1.4 source only, no Unix target here", "id": "DISK", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:40:42+00:00"}
- {"action": "start", "id": "IMPUI", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:40:42+00:00"}
- {"action": "pass", "evidence": "Vitest auth/jobs/overlays green (jobs.test has a new case: a job that ends after the next unlock leaves no notice); validate:locales 970 keys each. App suite 473 passed. Real debug app, throwaway sandbox, 84 MB Mini Diary file with 90,000 entries: window thread answered WM_NULL within 7 ms and the longest frame gap was 33 ms while entries were stored; the native Preferences item opened Preferences during the import; Cancel ended it in 41 ms, count stayed 20, no notice at the next lock. Manual lock 30 ms, OS lock message (WM_WTSSESSION_CHANGE) 0.6 s, idle lock: count stayed 20 each time and the unlock screen showed the notice; no notice after a lock without an import. Focus loss not driven: it uses the same lock path as idle", "id": "IMPUI", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:53:05+00:00"}
- {"action": "start", "id": "BUILTIN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:53:05+00:00"}
- {"action": "pass", "evidence": "Differential test (temporary copies of the 5780f062 parsers): 21,675 inputs per format, incl. all 7 fixtures, broken headers, duplicate fields, garbage, BOM, cut files and random TXT pieces: same entries or an error in both; dates-as-keys compared as a set. Kept tests: umlaut and date mark across read boundaries, limits, late/duplicate/invalid header, non-UTF-8. 107 import tests pass. Release, 200 MB per format through ImportRun into a journal: 2.3 to 2.5 s, peak 70 to 74 MB (5 at the same time). One 1,200 MB text: refused in 0.7 s, peak 263 MB. All formats read in parts, no exception needed. One difference for invalid files only: a date key that exists twice in the older Mini Diary format gives two entries, the old parser kept only the last", "id": "BUILTIN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:58:33+00:00"}
- {"action": "start", "id": "PICS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T18:58:33+00:00"}
- {"action": "pass", "evidence": "Core: invalid Base64, wrong type, damaged PNG and a BMP that declares 60,000 x 60,000 pixels each stop the import with 'Picture 2 of entry 3 (date)' and store nothing; the second try stores all entries, keeps the valid picture of the same entry, puts the note in place (also after sanitizing) and lists the omission; an injected database error in the second try rolls back. The error has no journal text; the message with the entry date is not logged. App suite 473, core import/images 152, clippy clean. Vitest 586 (second try, list, no second try after a disk error), type-check, 970 locale keys each", "id": "PICS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:01:55+00:00"}
- {"action": "start", "id": "SCRIPTIN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:01:55+00:00"}
- {"action": "pass", "evidence": "import_script.rs: old and new form give equal entries; endless loops (plain, inside try, with map and sort callbacks, nested functions) end within 1.5 s after a cancel and after the end of the store, in both forms; bad date, wrong type, bad n and invalid UTF-8 end the script also inside try, map and sort, with the original text; a line over the limit is refused after at most the limit plus two buffers; parts never cut a character at any buffer offset; both forms, returned list, own read_line function; an endless export script still stops at 1,000,000 operations. Core plugin/import 200, app 473, Vitest 818, clippy clean, 10 locales", "id": "SCRIPTIN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:08:07+00:00"}
- {"action": "start", "id": "EXPORT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:08:07+00:00"}
- {"action": "pass", "evidence": "Suite green on commit a146063b: app 476, core 896, crypto 57, Vitest 1778, type-check, clippy. export/run/tests.rs: JSON equals the golden files made with 5780f062 (all entries and a date range, only the export time differs); cancel, cancel after the last entry, lock, disk reserve, write error also when the exporter ignores it, and exporter error leave the older files byte-identical and no temporary file; each_change_of_the_journal_ends_the_export covers entries, tags, attachments and restored entries; the exported JSON imports again. commands/destination.rs refuses the journal, its side files, config.json and the backups folder through a junction, a dangling link, .., relative path, letter case, trailing dot, NTFS stream and a missing backups folder. Window: ExportOverlay.test.tsx for progress, Cancel, lock hint; 973 keys in 10 locales. Unix-only branches were not run on this computer", "id": "EXPORT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:53+00:00"}
- {"action": "start", "id": "MARKDOWN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:53+00:00"}
- {"action": "pass", "evidence": "Suite green on commit a146063b: app 476, core 896, crypto 57, Vitest 1778, type-check, clippy. markdown_is_the_same_as_before and markdown_with_inline_pictures_is_the_same_as_before compare text and asset bytes with golden files of 5780f062, all entries and a date range, one and several entries for a day; a_cancel_leaves_the_older_files; an_error_while_files_are_replaced_is_reported; other_files_in_the_assets_folder_stay; a_refused_destination_leaves_the_older_files; the app test for an assets link into a protected folder. The limit of all-or-nothing for many files is in the ADR and gets its user text in DOCS", "id": "MARKDOWN", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:53+00:00"}
- {"action": "start", "id": "LEGACY", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:53+00:00"}
- {"action": "pass", "evidence": "Suite green on commit a146063b: app 476, core 896, crypto 57, Vitest 1778, type-check, clippy. Commands, wrappers and asset writer removed in a146063b. git grep for export_json, export_markdown, exportJson and exportMarkdown in src, src-tauri, e2e and scripts finds no caller; AT-10 in docs/KNOWN_ISSUES.md is marked resolved", "id": "LEGACY", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:54+00:00"}
- {"action": "start", "id": "SCRIPTOUT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:34:54+00:00"}
- {"action": "pass", "evidence": "Release build: a format_entries() script exports a generated journal of 300 MB with 71,478 entries in 4.4 s with 72 MB peak memory; format_entries(entries) refuses the same journal with the 100 MB message and keeps the old file. export_script/tests.rs: both_forms_give_the_same_text, the_list_has_the_fields_of_earlier_versions, next_entry_has_tags_and_attachments, the_form_without_a_parameter_runs_when_both_exist, a_returned_text_is_refused_in_the_form_without_a_parameter, an_error_of_fenmark_ends_the_script_also_inside_try, an_endless_script_ends_with_a_cancel, an_endless_script_ends_at_the_disk_reserve, the_list_has_a_size_limit_and_single_entries_have_none_together; a lock is the same cancel (export/run/tests.rs, a_lock_is_reported_as_a_cancel_and_leaves_the_older_files). Date ranges are applied in the shared handle for every exporter (run_range tests). TODO-0117 closes with DOCS, when the guide describes the attachments field", "id": "SCRIPTOUT", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:38:11+00:00"}
- {"action": "start", "id": "MEASURE", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:38:24+00:00"}
- {"action": "pass", "evidence": "Table F13 in the exploration, release build of a146063b: all built-in imports, new-form import and export script, JSON and both Markdown exports at 30 and 300 MB, text and pictures. Largest difference of the peak is 2 MB (limit 50 MB); the peak of 72 MB comes from Argon2 at open. Exceptions named: parse(content) 226 MB at 95 MB and format_entries(entries), both limited to 100 MB. 71,478 entries store in 2.3 s, so there is no commit for each entry. Each run took less than 15 s; generated files were in D:/Repos/scratch/fenmark-measure", "id": "MEASURE", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:38:38+00:00"}
- {"action": "start", "id": "DOCS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:41:10+00:00"}
- {"action": "pass", "evidence": "All documents of the contract updated; API.md, both guides and the website pages match the code. Tests every_template_of_the_plugin_guide_works and every_template_of_the_user_documentation_works load and run all 8 templates (import results and export text compared). Searches for the operation and size limits find only correct statements. website:build-static run twice: identical diff. Links in the changed documents resolve (only links that were broken before remain). TODO-0117 archived. PHILOSOPHY.md unchanged. clippy clean", "id": "DOCS", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:44:29+00:00"}
- {"action": "start", "id": "E2E", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:44:44+00:00"}
- {"action": "retry", "hypothesis": "New spec: the generated JSON entries have no id, which the Mini Diarium format needs; the app refused the file correctly. Add ids to the fixture and show the dialog text in the timeout message", "id": "E2E", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:52:26+00:00"}
- {"action": "retry", "hypothesis": "The spec installs the plugins with raw commands after the unlock, but the dialogs load the list when they mount. Install them before the unlock", "id": "E2E", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T19:53:07+00:00"}
- {"action": "decide", "alternative": "Hold the task after two retries", "basis": "A clean worktree of the same code gave correct coverage; branch fix/crap-gate-function-spans found the same cause", "choice": "The CRAP result was not a new attempt at the E2E contract: ten changed functions got a smaller structure or a test, and an old build file was removed", "id": "E2E", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "rationale": "The violations mixed real increases with false ones from target/llvm-cov-target/debug/deps/mini_diarium_lib.dll of 2026-11-26", "revisit": "If the gate fails again after its branch is merged", "time": "2026-12-23T20:11:02+00:00"}
- {"action": "pass", "evidence": "pre-commit: 17 of 17 checks pass. test:e2e:local on commit 77621f3b: all spec files pass, with import-export.spec.ts. Windows looked at in light and dark theme", "id": "E2E", "plan": "d1327021e6b31474edcf61b59f78ba6399fd421b88dd69609b1a1fa5dd486beb", "time": "2026-12-23T20:11:03+00:00"}
