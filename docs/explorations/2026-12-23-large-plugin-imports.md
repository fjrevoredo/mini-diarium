# Exploration: Imports and exports of any size

- Status: v3 (2026-12-23). v1 (tell the user to split the file) was rejected. v2 covered import scripts only. v3 covers all imports and exports. The maintainer approved D1 to D5 on 2026-12-23. Reviews by Gemini Neon and GPT Astra 6.3 are processed (see "Review"). Steps 1 and 2 of the order of work are implemented.
- Question: How can Fenmark import and export a journal of any size, safely, with one design for the built-in formats and the plugins?
- Origin: TODO-0192. The implementation is TODO-0193.

## Resume here

- Where we stopped: all import and export paths read, built-in paths measured, one common design tested in a prototype.
- Decided: D1 (no operation limit), D2 (store while reading), D3 (PDF as a separate task).
- Also decided: D4 (pictures that cannot be read) and D5 (no edits during an export).
- Next step: run the [autonomous plan](../plans/2026-12-23-imports-and-exports-of-any-size-autonomous-plan.md). It starts with the lock and cancel design (see "Import and lock"). PDF is TODO-0195.

## Summary

All paths have the same cause: **Fenmark holds the complete journal or file in memory at one time.** The operation limit of the scripts is only the first symptom.

Recommended: **one entry at a time, everywhere**, with progress, Cancel, and all or nothing. Zotero and Joplin work this way for import and export.

| Built-in JSON formats | Today | One entry at a time (prototype) |
|---|---:|---:|
| Import 10 MB of text (6,060 entries) | 16 to 42 s | 0.3 s |
| Export 300 MB with pictures to JSON, memory | 1,429 MB | 73 MB |
| Export 300 MB of text to JSON, memory | 1,650 MB | 73 MB |
| Largest import file | 100 MB | No limit found (300 MB tested) |

The import is faster because of the single transaction (F8). One entry at a time gives the constant memory and removes the file limit.

"Today" is the state before step 2 of the order of work.

Two problems need attention first:

- **A journal export of more than 100 MB cannot be imported again**, because the import refuses the file (F9).
- **Both Day One importers crash on some text with accents or umlauts** (F12). This is a separate, small bug. Corrected with step 1.

## Scope and assumptions

- In scope: Mini Diary, Day One JSON, Day One TXT, jrnl, import scripts, JSON export, both Markdown exports, export scripts, PDF.
- Out of scope: the Markdown import of the editor. It puts one file of at most 1 MiB into one entry.
- TODO-0192 and TODO-0193 say that the safety limits stay. This design keeps the limits for memory, files and network, and proposes a different protection for endless loops (D1).
- The fixtures are invented. Times are approximate.

## How it works today

| Path | Complete content in memory | Other limits |
|---|---|---|
| Built-in imports | File text and all entries. Mini Diary also parses the JSON twice | 100 MB file, one transaction for each entry |
| Import scripts | The same | The same, and 1,000,000 operations |
| JSON export | All entries with all pictures, a second copy as a JSON tree, then the complete text | Writes directly to the target file |
| Markdown exports | All entries with all pictures, then the complete text | The same |
| Export scripts | The same | The same, 1,000,000 operations, 100 MB for one text |
| PDF | One HTML page with all entries, then the complete PDF as a list of numbers | F11 |

- No path shows progress or has a Cancel button.
- The code is in `src-tauri/src/commands/import.rs`, `plugin.rs` and `export.rs`, `crates/mini-diarium-core/src/import/` and `export/`, and `src/lib/pdf.ts`.

## Findings

F1 to F7 are about import scripts. F8 to F12 are about all paths.

### F1: File size does not predict the cost

Method: a copy of the core crate outside the repository, release build, with a counter in the engine. Each script ran without the limit to count the operations, then with the real limit. Files are 0.9 to 1.0 MB.

The scripts: the JSON template of the user guide, a text script that works line by line, a CSV script that works character by character, and the toolittle RTF importer (TODO-0183).

| Script | Entry shape | Operations | File size at the limit | Result |
|---|---|---:|---:|---|
| JSON template | 1 paragraph of 100 characters | 78,431 | 12.75 MB | OK |
| JSON template | 5 paragraphs of 300 | 7,595 | over 100 MB | OK |
| JSON template | 1 paragraph of 10,000 | 1,199 | over 100 MB | OK |
| Lines | 1 paragraph of 100 | 652,519 | 1.53 MB | OK |
| Lines | 5 paragraphs of 300 | 189,894 | 5.27 MB | OK |
| Lines | 40 paragraphs of 30 | 1,704,501 | 0.59 MB | Stopped |
| Lines | 1 paragraph of 10,000 | 7,644 | over 100 MB | OK |
| CSV by character | all four shapes | about 17,000,000 | 0.06 MB | Stopped |
| toolittle RTF | 1 paragraph of 100 | 9,365,262 | 0.11 MB | Stopped |
| toolittle RTF | 5 paragraphs of 300 | 3,874,813 | 0.26 MB | Stopped |
| toolittle RTF | 40 paragraphs of 30 | 10,467,838 | 0.10 MB | Stopped |
| toolittle RTF | 1 paragraph of 10,000 | 294,714 | 3.39 MB | OK |
| toolittle RTF | 1 paragraph of 300 and a picture of 100 kB | 40,209 | 22.51 MB | OK |

Each script counts something different: entries (JSON), lines (text), characters (CSV), or RTF groups and control words (toolittle).

Size is a useful signal only when the script and the entry shape stay the same. The cost then grows in a straight line: 250 to 4,000 equal entries cost 2.0 to 32.1 million operations in the toolittle script. That helps the user after a failure ("half of the period needs about half of the work"), not before the first run.

### F2: The limit error has two texts, and neither helps the user

- `Too many operations` comes from Rhai. `Script terminated` comes from the additional counter in `create_sandboxed_engine`, which includes callbacks. The toolittle script gave the second text in all three cases that stopped.
- The import window shows them as they are, for example `Rhai script error: Script terminated (line 3, position 48)`. They do not say that nothing was imported.
- A script cannot catch either error with `try`. This was tested for the first text; the Rhai source lists both as not catchable (`is_catchable`, Rhai 1.27.0).
- Do not match the text, because a script can throw the same words. Match the innermost Rhai error variant: `ErrorTooManyOperations`, or `ErrorTerminated`, which only the counter can cause.

### F3: A storage failure leaves partial entries

`store_entries` (`src-tauri/src/commands/import.rs`) stores each entry in its own transaction. A test in the copied core crate ran the same loop with 200 entries and a full database:

| Storage | Entries stored after the failure |
|---|---:|
| One transaction for each entry (today) | 35 |
| One transaction for all entries | 0 |

A second try then adds those 35 entries again, because an import never merges. This is independent of the operation limit, and applies to all importers. `with_write_transaction` already supports nested units, but it is private to the core crate. Thus core needs a public function that stores a list of entries.

### F4: Batches work, also for a format with state

The prototype calls `parse_batch(content, state)` again and again. Each call has a new engine with the current limits and returns entries plus the state for the next call.

| Script | Entries | File | Batches | Largest batch | Total operations | Same entries as one run |
|---|---:|---:|---:|---:|---:|---|
| Lines | 4,000 | 6.09 MB | 2 | 578,063 | 1,156,119 | Yes |
| Lines | 10,000 | 15.22 MB | 5 | 578,063 | 2,890,269 | Yes |
| toolittle RTF | 1,000 | 2.08 MB | 32 | 273,870 | 8,124,852 | Yes |
| toolittle RTF | 4,000 | 8.33 MB | 122 | 448,652 | 32,431,758 | Yes |
| toolittle RTF | 10,000 | about 21 MB | none | over 1,000,000 | n/a | Stopped in the first batch |

"Same" means equal count, dates, titles and text.

- Batches cost 1 % more operations or less. The toolittle script was also faster (4.3 s, not 17.5 s), because its list of finished entries stays short.
- Fenmark cannot split a file itself. An RTF part needs the header and the open groups, and a quoted CSV field can contain line breaks. Only the script knows a safe position.
- Batches raise the limit, they do not remove it. The preparation of the toolittle script reads the complete file in one call, and that call has the limit too.

### F5: A higher fixed limit does not solve it

An endless loop with callbacks stopped after 0.15 s with 1 million operations, 1.5 s with 10 million, and 35 s with 100 million. The toolittle script needs 32 million for 4,000 entries. Each fixed number is too low for some file or too high for a bad script. The real gap is that the user cannot cancel an import.

### F6: How other tools do it

Checked on 2026-12-23 in the source or the official documentation.

| Tool | Work limit | Large input | Protection |
|---|---|---|---|
| [Zotero translators](https://www.zotero.org/support/dev/translators/coding) (import scripts of many authors) | None found in the [import code](https://github.com/zotero/translate/blob/master/src/translation/translate.js) | `Zotero.read()` gives a line or a number of characters. `item.complete()` hands over one item, and asynchronous translators save it at once | Sandbox. Progress is bytes read of the total |
| [Joplin, Evernote import](https://github.com/laurent22/joplin/blob/dev/packages/lib/import-enex.ts) | None found | Reads the file as a stream, pauses it while it saves the notes, then continues | Progress for each note. One bad note does not stop the import |
| [Obsidian Importer](https://github.com/obsidianmd/obsidian-importer/blob/master/src/import-context.ts) | None found | Works item by item | Progress, pause and cancel between items |
| [Extism](https://docs.rs/crate/extism/1.30.0/source/src/plugin.rs) (runs plugins in other apps) | A time limit that the app can set | n/a | A cancel handle that works from a different thread |
| [Redis scripts](https://redis.io/docs/latest/develop/programmability/) | No automatic stop | n/a | After a time limit, the operator can stop the script |
| [Shopify Functions](https://shopify.dev/docs/api/functions/latest) | 11 million instructions | **The limit grows with the input** above 200 cart lines | Stops the function |

- Shopify is the only one here with an instruction limit. It runs code of other companies on its own servers for each checkout. Fenmark runs one import that the user started, on the computer of the user.
- Rhai documents this case itself: use `on_progress` to stop a script [for any reason](https://github.com/rhaiscript/book/blob/master/src/safety/progress.md), for example a time limit. Fenmark already uses this function for its counter.
- Zotero is not perfect: it holds the complete file as text, and its forum has reports of large imports that failed. Reading from the file, as Joplin does, prevents that.

### F7: The design works in our engine

The prototype has no operation limit and stops at a time limit through `on_progress`. Entries have 5 paragraphs of 300 characters. Several runs used the computer at the same time, so the times are approximate.

| Script | File | Returns a list (today's contract) | `add_entry` | `read_line` and `add_entry` |
|---|---:|---:|---:|---:|
| JSON template | 50 MB | 16.5 s | 0.6 s | n/a |
| Lines | 10 MB | 1.9 s | 0.2 s | 0.2 s |
| Lines | 50 MB | over 25 s | 1.4 s | 0.9 s |
| Lines | 300 MB | not tested | not tested | 9.2 s |
| CSV by character | 10 MB | 8.6 s | 9.2 s | 6.9 s |
| CSV by character | 50 MB | over 25 s | over 25 s | over 40 s |
| toolittle RTF | 10 MB | over 25 s | 9.4 s | not tested |
| toolittle RTF with pictures | 89 MB | not tested | 7.0 s | not tested |

- These times are for the script only. Cleaning, encryption and storage are not included.
- Where the list and `add_entry` both finished, the entries were the same: count, dates, titles and text.
- **The list is the second problem.** With a list, the time grows faster than the file. The likely cause is that Rhai measures the complete list again and again for its size limits. Without the operation limit, old scripts work, but large files are slow. `add_entry` removes this.
- The slowest script needed about 0.7 s for each MB at 10 MB. It did not finish 50 MB in 40 s, so the time for large files is not known.
- The toolittle script needed one changed line for `add_entry`. At 50 MB of text without pictures (24,015 entries, 65 years of daily entries) it reached the limit of 1,000,000 list items, because it splits the complete file. It must read in parts to go further.
- The stop came at most 0.03 s after the time limit in these runs, so Cancel can react quickly. One long call of a built-in function cannot be interrupted.

### F8: One transaction for each entry is the slow part of an import

Release build, 10 MB of text, 6,060 entries, stored in a real encrypted journal file:

| Storage | Store time (3 runs) |
|---|---:|
| One transaction for each entry (today) | 16 s, 24 s, 42 s |
| One transaction for all | 0.1 s |

With 90 MB (54,545 entries), today's method did not finish in 80 s. One transaction needed 1.6 s for the complete import. Thus the correction of F3 also makes each import much faster.

### F9: Built-in paths, whole file against one entry at a time

The prototype reads the JSON as a stream ([documented method of serde](https://serde.rs/stream-array.html)), cleans and stores each entry in one open transaction. The export reads one entry, adds its pictures, and writes it. About 73 MB of the peak is the password function when the journal opens, so 73 MB means "no visible growth".

| Work | Data | Today | One at a time |
|---|---|---:|---:|
| Import, one transaction in both | 90 MB text | 1.6 s, 326 MB | 2.1 s, 74 MB |
| Import, one transaction in both | 90 MB pictures | 1.9 s, 278 MB | 5.4 s, 73 MB |
| Import | 300 MB text (181,818 entries) | Refused (100 MB) | 9.3 s, 73 MB |
| Import | 300 MB pictures | Refused (100 MB) | 22.6 s, 73 MB |
| JSON export | 90 MB text | 0.5 s, 481 MB | 2.2 s, 73 MB |
| JSON export | 300 MB text | 1.7 s, 1,650 MB | 8.7 s, 73 MB |
| JSON export | 300 MB pictures | 1.3 s, 1,429 MB | 1.0 s, 73 MB |
| Markdown export | 300 MB pictures | 1.1 s, 538 MB | Not tested |

- The stream is slower for text, because it reads each entry with its own query and reads the file in small parts. It is still fast enough, and it can be made faster.
- The prototype is simpler than the real formats: no tags or attachments, no line breaks in the JSON, and no old Mini Diary format with dates as keys. The memory result is the important one, the times are approximate.
- **Export and import do not match today.** A journal with 300 MB of pictures can be exported to JSON, but Fenmark refuses that file on import.

### F10: Other tools export in the same way

- Zotero gives export scripts [`Zotero.nextItem()` and `Zotero.write()`](https://www.zotero.org/support/dev/translators/coding): get one item, write its text.
- Joplin calls [`processItem` for each note](https://github.com/laurent22/joplin/blob/dev/packages/lib/services/interop/InteropService.ts) and reports progress after it.

These are the mirror image of `read()` and `item.complete()` for the import.

### F11: PDF has its own problem

From the source, not measured:

- `src/lib/pdf.ts` calls html2canvas once for each PDF page, and each call copies the complete HTML document. Twice as many entries give twice as many pages, and each page costs twice as much. The time grows with the square of the size.
- The finished PDF goes to the backend as a list of numbers in one message.
- `ExportOverlay.tsx` cleans the complete HTML and decodes all pictures before the first page.
- `print_entries` and `write_pdf_file` run on the window thread, so the window stops during that time.

The user can already select a date range, so a smaller PDF is possible today.

### F12: Day One imports crash on some text (separate bug)

If an entry has no line break and more than 100 bytes, `extract_title_and_text` cuts the text at byte 100. If a character such as "ä" or an emoji crosses this position, the program panics. A run confirmed it in `dayone.rs:170` and `dayone_txt.rs:169`. Nothing is stored, and Fenmark locks the journal, because a background task failed. The correction is one line in each file and does not need this design.

### F13: The finished code

Release build of commit a146063b, 2026-12-23, AMD64 desktop with Windows 11, generated journals. Text entries have about 4 KB, picture entries have one random PNG picture of 0.7 MB. "Peak" is the largest working set of the process.

| Path | 30 MB: time, peak | 300 MB: time, peak |
|---|---|---|
| Import Mini Diary JSON, text | 0.2 s, 72 MB | 2.3 s, 72 MB |
| Import Mini Diary JSON, old form with dates as keys | 0.2 s, 72 MB | 2.3 s, 72 MB |
| Import Day One JSON | 0.2 s, 72 MB | 2.3 s, 72 MB |
| Import jrnl JSON | 0.2 s, 72 MB | 2.4 s, 72 MB |
| Import Day One text | 0.2 s, 72 MB | 2.5 s, 72 MB |
| Import script, `parse()` | 0.2 s, 72 MB | 2.5 s, 72 MB |
| Import Mini Diary JSON, pictures | 0.8 s, 72 MB | 9.3 s, 72 MB |
| Import script, `parse()`, pictures | 0.8 s, 72 MB | 8.8 s, 74 MB |
| Export JSON, text | 0.4 s, 72 MB | 4.2 s, 72 MB |
| Export Markdown, text | 0.7 s, 72 MB | 7.0 s, 72 MB |
| Export Markdown with inline images, text | 0.7 s, 72 MB | 7.0 s, 72 MB |
| Export script, `format_entries()`, text | 0.5 s, 72 MB | 4.4 s, 72 MB |
| Export JSON, pictures | 0.1 s, 72 MB | 1.0 s, 72 MB |
| Export Markdown, pictures in `assets/` | 0.2 s, 72 MB | 1.6 s, 72 MB |
| Export Markdown with inline images, pictures | 0.8 s, 72 MB | 6.3 s, 72 MB |
| Export script, `format_entries()`, pictures | 0.1 s, 72 MB | 1.2 s, 72 MB |

- **The peak does not grow with the journal.** The 72 MB are the password step when the journal opens (Argon2 uses 64 MB). The import or export itself stays below that.
- **Exceptions.** The two old script forms hold everything in memory, so they keep a limit of 100 MB. `parse(content)`: 30 MB in 0.6 s with 77 MB, and 95 MB in 4.3 s with 226 MB. `format_entries(entries)`: 30 MB in 0.5 s with 88 MB (text) or 103 MB (pictures). At 300 MB, both stop with the message about the limit.
- Day One and jrnl files carry no embedded pictures, so there is no picture row for them.
- The check of a destination takes about 2 ms in a debug build. A Markdown export does it once for each file in `assets/`.

## Recommendation

One shared path. A format, built-in or script, only knows how to read or write **one entry**. Fenmark does the rest.

| Step | Import | Export |
|---|---|---|
| 1 | Snapshot of the journal, as today | Open a temporary file next to the target |
| 2 | The format reads the file in parts and hands over one entry | Fenmark reads one entry with its pictures |
| 3 | Fenmark checks, cleans and stores it in one open transaction | The format writes it |
| 4 | Success: commit. Error or Cancel: roll back | Success: rename to the target. Error or Cancel: delete the temporary file |

The same for all paths:

- **Progress**: bytes read for an import, entries written for an export.
- **Cancel**, checked between entries, and inside a script through `on_progress`. Locking or changing the journal and closing the app also cancel.
- **All or nothing**: a second try never makes duplicates, and a failed export never damages an older export file.
- **Limits for one entry, not for the file**: the 100 MB file limit goes away. The limits for one picture or attachment (20 MB) and for one script value stay. One entry also needs a size limit.

Scripts get four functions with the Zotero model:

| | Import | Export |
|---|---|---|
| Get data | `read_line()`, `read(n)` | `next_entry()` |
| Give data | `add_entry(entry)` | `write(text)` |

Old scripts with `parse(content)` and `format_entries(entries)` continue to work without a change. They still need the complete content in memory, so the 100 MB limit stays for them.

### Import and lock

An open import keeps the journal busy. Today the lock paths wait for the journal **before** they cancel anything. With a script that never ends, the screen lock would wait forever and the key would stay in memory. The import must therefore work like this:

1. **Cancel comes first, and no new import can start.** Each lock, switch and close path does both before it waits for the journal or saves the editor. Neither may need the journal. The generation counter of the search (`SearchGeneration`) is not sufficient alone, because it lets a new job start at once. Thus only one import or export runs at a time. It is registered with its session before the work starts, and checks that session again when it takes the journal. New jobs are possible again after an unlock, or after a lock or switch that failed. Affected: `auto_lock_after_flush_core`, `lock_diary`, `switch_journal`, `remove_journal`, `try_close` in `exit.rs`, `flushForLock` in `src/state/auth.ts`, and `switchJournal` in `src/state/journals.ts`.
2. **Reading and storing run in two threads** with a small queue, limited by size. The storing thread checks the cancel signal at short intervals. Thus a slow network drive or a long script call cannot delay the lock. A stalled write to the journal itself still can.
3. **No command on the window thread waits for the journal** during an import. `lock_diary`, `switch_journal`, `remove_journal`, and the commands behind the Preferences menu do this today.
4. **The end is explicit.** The storing thread commits only after the reading thread reports success, and that includes a check to the end of the file. A closed queue, a crash, an error or Cancel means roll back. If storing fails, the queue closes, so the reading thread stops too. The storing thread releases the journal before it waits for the other thread. The reading thread never gets the key or the database connection.
5. **After the commit it is too late for Cancel.** Fenmark then reports success, because a second try would make duplicates.
6. **A lock cancels the import**, also the lock after a time without input or after a change of window. The import window must say this before the start, and the unlock screen must say it after a cancel.

The rule "no file work inside a write transaction" needs a documented exception for this path.

### Rules for script functions

- `add_entry` and `write` check the cancel signal.
- `read_line()` has a maximum line length, checked while it reads. `read(n)` has a maximum `n`, counts characters, and never cuts a character.
- A script must not be able to catch an error of Fenmark (invalid date, full disk, Cancel) with `try`. Fenmark keeps the real error and stops the script with `ErrorTerminated`.
- `parse()` and `format_entries()` without a parameter select the new functions. With a parameter, the old contract applies. If a script has both, Fenmark uses the new one, so one file can support old versions. A script that uses `add_entry` and also returns a list gets an error.
- `validate_script` and `src/lib/plugin-errors.ts` must know the new form.
- `next_entry()` must include tags and attachment names from the start (TODO-0117).
- Stop when little disk space is left. An endless `add_entry` or `write` loop otherwise fills the disk until the user clicks Cancel.

### Rules for exports

- An export takes the journal for one entry at a time. It stops if the session changed. For changes in the same session, see D5.
- Old export scripts get all entries in one list. The 100 MB limit is for one text and does not limit this list, so they need their own limit for the total size.
- Markdown needs the number of entries for each date first, because the heading depends on it. The date is not encrypted, so one query is sufficient.
- Markdown uses fixed names (`assets/image-1.png`), so a second export into the same folder replaces the files of the first one, also today. Write the new files to a temporary folder and move them only at the end. This move is not atomic for many files, so the promise "never damages an older export" is complete only for exports with one file.
- After a crash, the temporary file stays in the target folder as readable text. Mention this in the user guide.
- Exports must use `ensure_safe_destination`, as attachments do, so that they cannot replace the journal or `config.json`. This check is missing today.

### Other rules

- Limits apply while Fenmark reads, not after it. This includes one JSON text, all pictures of one entry, the queue, and the width and height of a picture. Today Fenmark decodes a picture completely before it knows its dimensions, so a small file can need much memory.
- The Mini Diary import checks the complete structure first today. With a stream, an error at the end of the file causes a roll back instead. Error messages must keep the correct entry number.
- The legacy commands `export_json` and `export_markdown` must use the shared path or be removed (AT-10 in `docs/KNOWN_ISSUES.md`).

### Order of work

Each step is useful alone:

1. Day One crash (F12). **Done.**
2. One transaction for each import (F3, F8). **Done.**
3. Cancel, progress and the rules of "Import and lock", with the present import code.
4. Built-in imports read one entry at a time (D2).
5. New functions for import scripts. Only now the operation limit goes away (D1).
6. Shared export path for JSON, Markdown and scripts (D5).
7. PDF (D3).

### Rejected

| Option | Reason |
|---|---|
| Increase the 100 MB limit only | The memory use grows to several times the file size (F9) |
| Warn by file size | The size does not predict the cost of a script (F1) |
| Tell the user to split the file | Moves our problem to the user, and makes duplicates likely |
| Batches with `parse_batch` (v1) | Works (F4), but it is our own invention, and it is more difficult for script authors |
| A limit that grows with the file size | Used by Shopify, but the cost for each kB differs by a factor of more than 1,000 here (F1) |
| A fixed time limit | Depends on the speed of the computer, and stops a good import that is only slow |

## Decisions

### D1: Replace the operation limit of scripts with progress and Cancel?

**Approved 2026-12-23.** Recommendation: yes, for import and export scripts. Without this change, a script cannot be independent of the size.

Cost: an endless loop in a bad script runs until the user clicks Cancel, and uses one processor core until then. If it adds or writes data, it also fills the disk. The journal does not change: after a roll back of 300 MB, the journal file had its old size again (tested). The documentation that promises 1,000,000 operations must change: `docs/user-plugins/USER_PLUGIN_GUIDE.md`, `docs/USER_GUIDE.md`, `website/docs-src/06-plugins.md` and the `security-stance` skill.

### D2: Store while reading, or collect all entries first?

**Approved 2026-12-23.** Recommendation: store while reading, in one transaction. Only this makes the memory independent of the file size. The database writes encrypted entries only, so no plaintext reaches the disk.

Cost: the journal is busy during the import. For the slowest script this can be minutes. v2 proposed to collect first. That keeps the journal free, but large files with pictures need much memory.

### D3: Make PDF a separate task?

**Approved 2026-12-23.** Recommendation: yes. The solution is different: draw one day at a time, not the complete journal for each page, and send the PDF in parts. It needs its own measurement in the real app.

### D4: What happens with a picture that Fenmark cannot read?

Such a picture stops the complete import. Before step 2, the import also stopped there, but kept the entries before it. The message does not say which entry has the problem.

**Approved 2026-12-23.** Recommendation: stop, as now, but name the entry. Then offer a second try that leaves out only the pictures that cannot be read, puts a visible note in their place, and lists them. Errors of the database, the disk or the encryption always stop the import.

### D5: What happens when the journal changes during an export?

Today the export holds the journal, so all entries come from the same moment. With one entry at a time, an edit could give a mixed result.

**Approved 2026-12-23.** Recommendation: block edits while an export runs, as the export window does, and let lock and Cancel through.

## Review

Gemini Neon reviewed v3 on 2026-12-23: diagnosis and solution are sound with changes. We checked the findings in the source.

| Finding | Result |
|---|---|
| The lock paths wait for the journal before they cancel | Correct, added to "Import and lock" |
| Limits, characters and errors of the script functions | Correct, added |
| Markdown files are not all or nothing, headings need a count | Correct, added |
| The form of new scripts is not defined | Correct, added |
| The summary gave the speed to the wrong change | Correct, changed |
| An endless loop can fill the disk | Correct, added |
| A roll back leaves the journal file large forever | **Wrong.** Test: 1.1 MB before, 307 MB during the import, 1.1 MB after the roll back |
| Limit the output of a script by a factor of the input size | Not used. A check of the free disk space is simpler and cannot stop a good import by mistake |

GPT Astra 6.3 reviewed the result on 2026-12-23: ready for the plan after four changes.

| Finding | Result |
|---|---|
| After Cancel, a new import could start before the lock gets the journal | Correct, added to "Import and lock" |
| Success, errors and Cancel between the two threads are not defined | Correct, added |
| Limits must apply before the memory is used, also for picture dimensions | Correct, added |
| One bad picture stops the complete import | Correct, D4 |
| An edit during an export gives a mixed result | Correct, D5 |
| "0.7 s for each MB" is not supported for large files | Correct, changed |
| Step 3 is too large | Correct, divided into three steps |

Both reviews keep one transaction and two threads. Astra also compared a separate encrypted database for the import. That needs more disk space and cleanup after a crash, and is useful only if the user must be able to write during an import.

## Not verified

- The design with two threads. The prototype used one thread.

- Real export files: none are in the repository, and the toolittle sample is private.
- Streams for Day One JSON, Day One TXT, jrnl and Markdown. Day One JSON and jrnl also have a list of entries, so the tested method should fit.
- The new export functions for scripts. Only the import functions were tested in the engine.
- The PDF times, and the behavior of the window while an import holds the journal.
- Attachments in the export measurements. The export already decrypts them one at a time.
- "None found" means that the code that we read has no such limit. We did not test the other apps.
