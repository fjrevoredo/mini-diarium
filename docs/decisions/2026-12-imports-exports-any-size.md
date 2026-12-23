# Imports and exports of any size

Accepted for TODO-0193. An import or export handles one entry at a time, shows progress, can be cancelled, and changes everything or nothing. Evidence and rejected options: [exploration](../explorations/2026-12-23-large-plugin-imports.md).

## Jobs

An import or an export is a *job*. `Jobs` in `DiaryState` admits one job at a time and does not use the `db` mutex.

| State | Meaning |
|---|---|
| Admitted | Registered with its ID and its journal session, before the work is scheduled |
| Running | The work has started. It checks the cancel signal at least every 50 ms while it waits |
| Committing | The result is becoming permanent. Cancel is too late, and the job reports success |
| Ended | Removed from `Jobs`. The next job is possible |

One atomic value decides between Cancel and commit, so exactly one of them wins. A user who gets "success" after a late Cancel does not import a second time and make duplicates.

**A path that locks, switches, replaces, moves or closes the journal works in this order:**

1. Close the admission and cancel the running job. Neither needs the journal.
2. Drain the editor.
3. Take `backup_ops`, then `db`.

The admission is closed for as long as the path holds its guard (`Jobs::close`). It opens again when the guard drops, also after an error or a refused close. A job belongs to one session, so a job from before a lock cannot write into the journal that is open after it.

The frontend sends its own cancel before it drains the editor, because a save would otherwise wait for the job. The backend remembers the last cancelled ID, so a job that arrives after its own cancel is refused.

A lock cancels a job. The import window says this before the start, and the unlock screen says it after a cancel.

Limits of this promise: a stalled write to the journal file and a snapshot that is running still delay a lock.

## The window thread

An import holds `db` until it ends. A synchronous Tauri command runs on the window thread, so one that waits for `db` freezes the window, and with it the Cancel button.

| Commands | Result |
|---|---|
| `lock_diary`, `reset_diary`, `change_diary_directory`, `switch_journal`, `remove_journal` | Moved to a worker thread. Each one closes the admission first |
| Tags, attachments, fonts, images, statistics, word counts, password and key file commands, `print_entries`, `list_auth_methods`, `can_replace_password_with_key_file` | Moved. `JournalRef` refuses them if the journal was locked or switched while they waited |
| `is_diary_unlocked`, `peek_auth_slot_types`, `list_backups`, `get_backup_health`, `list_backups_unauthenticated`, `set_user_backups_enabled` (checks the journal ID), snapshot inspection, `generate_debug_dump` | Moved |
| `create_diary`, `create_diary_auto`, `unlock_diary` and its variants | Stay. The journal is closed, so no job runs |
| `cancel_job`, `get_job_progress`, `cancel_search` | Stay. They use their own mutex and must answer at once |
| Window close (`exit.rs`) | Uses `try_lock` in a poll and never waits on the window thread |

All other synchronous commands use neither `db` nor `backup_ops`.

## Import

Two threads with a queue between them:

- The **reading thread** reads the file, runs the parser or script, and checks and cleans each entry. It never gets the key or the connection.
- The **storing thread** holds `db` and one write unit. It encrypts and stores.

The storing thread commits only after an explicit success message, which the reading thread sends after the end of the file. A closed queue, an error, a panic or Cancel rolls back. The storing thread releases `db` before it waits for the reading thread, so a reader that hangs on a network drive cannot hold the journal.

A panic of the storing thread locks the journal, as for every background task. A panic of the reading thread gives an error, and the journal stays open.

The built-in parsers read their file in parts and hand over each entry when it is complete. The entries keep the order of the file. If a Mini Diary file has the same date key twice, both entries are imported, because one of them would otherwise disappear without a message.

A picture that cannot be read stops the import and names the entry. The user can then start again without such pictures: a note takes the place of each one, and the result lists them. An import never leaves out a picture without this explicit choice.

**Exception:** the rule "no file I/O inside a core write unit" does not apply to this path. The file is read on the other thread, but the write unit stays open during that time. The alternative, to collect all entries first, needs memory for the complete file.

## Export

An export takes `db` for one entry at a time and checks the session each time. It writes to a temporary file next to the target, flushes it, and renames it at the end. Each target and temporary path passes `ensure_safe_destination`.

The export compares the change counter of the connection at each entry. A change stops the export, so the file never mixes two states of the journal. The window also blocks edits. The counter covers every command, and a list of blocked commands would not.

Markdown with assets writes many files. They go to a temporary folder first and are moved at the end. This last step is not atomic: if it fails in the middle, the export reports it.

After a crash, a temporary file or folder can stay next to the target. It holds readable text, as the export itself does.

## Scripts

`parse()` and `format_entries()` without a parameter use the functions `read_line`, `read`, `add_entry`, `next_entry` and `write`. The forms with a parameter keep working. If a script has both, the new form runs.

There is no operation limit. Cancel, a lock and the disk reserve stop a script. An error of Fenmark and Cancel use Rhai's `ErrorTerminated`, which `try` cannot catch. Fenmark keeps the original error and shows it.

## Limits

A limit applies to one entry or one value, not to the file, and is checked while Fenmark reads.

| Limit | Value | Reason |
|---|---|---|
| One picture or attachment | 20 MB | Unchanged |
| One entry, all its pictures as Base64 included | 256 MiB | More than twice the largest complete file of before |
| One text in a JSON file | 256 MiB | The same, because the text holds the pictures |
| `read_line()` | 32 MiB | One line with the largest picture as Base64 (27 MiB) |
| `read(n)` | 8,000,000 characters | At most 32 MiB of UTF-8 |
| Picture width and height | 32,768 pixels each | Longer than panoramas of phones (about 16,000) |
| Picture area | 120 million pixels | A camera with 108 million pixels passes. Needs at most 480 MB for the decode |
| Queue between the threads | 16 MiB, or one larger entry | Keeps the reader busy without a large copy |
| File for `parse(content)` | 100 MB | Unchanged. The script needs the complete text |
| Text of all entries for `format_entries(entries)` | 100 MB | The same as for `parse(content)` |
| One value in a script | 100 MB of text, 1,000,000 items | Unchanged |
| Free disk space during a job | 200 MiB stay free | The system and the journal continue to work. An endless loop cannot fill the disk |

If Fenmark cannot read the free space, the job continues. A full disk then gives a normal write error and a roll back.
