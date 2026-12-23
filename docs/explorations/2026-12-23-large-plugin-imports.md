# Exploration: Large imports under the plugin execution limit

- Status: v1, complete (2026-12-23). The recommendation waits for the maintainer's decision.
- Question: How must Fenmark handle an import file that needs more than the 1,000,000 operations of one plugin run?
- Origin: TODO-0192. The implementation is TODO-0193.

## Resume here

- Where we stopped: measurements done, recommendation written.
- Open decision: D1, whether TODO-0193 includes batches (part B) or only part A.
- Next step: decide D1, then do TODO-0193.

## Summary

**Do not add a file-size check.** At the same size of about 1 MB, the cost went from 1,199 to 17,394,223 operations. The size at which a file reaches the limit went from 0.06 MB to more than 100 MB, and it changed by a factor of 200 inside one plugin.

A normal run is a better check than an estimate. A plugin that hits the limit stops in less than one second, and nothing is stored.

Recommended for TODO-0193:

- **Part A, necessary:** recognize the limit error, explain it, and store each import in one transaction.
- **Part B, optional:** let a script read its file in batches through a new optional function, `parse_batch`. Each batch has the current limits, and fixed limits apply to the complete import.

## Scope and assumptions

- In scope: import scripts (`.rhai`). The built-in importers are Rust code and have no operation limit.
- Out of scope: export scripts, which have the same limit.
- The safety limits stay (TODO-0192, TODO-0193).
- The fixtures are invented. Real files can cost more or less, so the numbers show the spread and are not exact limits.

## How it works today

- One run has 1,000,000 operations (`MAX_OPERATIONS` in `crates/mini-diarium-core/src/plugin/rhai_loader/runtime.rs`). One native call, for example `replace` or `split`, costs about the same for a short and a long text.
- The only size check is 100 MB for the file (`src-tauri/src/commands/import.rs`).
- The script returns all entries before the first one is stored (`run_import_plugin_inner` in `src-tauri/src/commands/plugin.rs`). Therefore the limit error never leaves partial entries.

## Findings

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

A second try then adds those 35 entries again, because an import never merges. This is independent of the operation limit, applies to all importers, and must be corrected for TODO-0193. `with_write_transaction` already supports nested units, but it is private to the core crate. Thus core needs a public function that stores a list of entries.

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

### F5: A higher limit is the wrong tool

An endless loop with callbacks stopped after 0.15 s with 1 million operations, 1.5 s with 10 million, and 35 s with 100 million. The user cannot cancel an import, and the toolittle script needs 32 million for 4,000 entries. A limit that is high enough for real files is too high for a bad script.

## Options

| Option | Predicts or prevents the failure | Keeps the limits | Work | Verdict |
|---|---|---|---|---|
| Warn by file size | No: many false warnings and missed failures (F1) | Yes | Small | Reject |
| Size limit in the script header | Partly: one shape only (F1) | Yes | Small | Reject |
| Clear error with advice after the failure | Explains it at once | Yes | Small | **Part A** |
| Batches with `parse_batch` | Prevents it if the script supports it (F4) | Yes, with limits for the complete import | Medium | **Part B** |
| Fenmark splits the file | Unsafe for formats with state (F4) | Yes | Large | Reject |
| Higher limit | Moves it | No (F5) | Small | Reject |

## Recommendation

### Part A: explain the failure and store all or nothing

1. Return one fixed error for both limit variants (F2) and give it a translated text in all locales.
2. Store all entries of an import in one transaction (F3).
3. Proposed English text:

> This file needs more work than Fenmark lets a plugin do in one import. Nothing was imported. Export a shorter period, or split the file into smaller files, and import each one once. The files must not contain the same entries, because an import always adds new entries.

Advice for plugin authors in the user guide:

| Format | How to make smaller files |
|---|---|
| JSON | Split between items of the list. Each file must be a complete list |
| CSV | Split between records, and repeat the header row. A quoted field can contain line breaks |
| Text, Markdown | Split before a date line |
| RTF, HTML, XML | Do not cut the file. Export shorter periods from the source app |

If a small file still fails, use built-in functions such as `split` and `replace` in the script. A loop over each character is the most expensive method (F1).

### Part B: batches that the script controls

`parse_batch` is optional, and scripts with only `parse` do not change. Rules that keep the import safe:

- Each call keeps the current limits. The limits for entries, text and state are the same as for one run.
- The complete import also has limits: a maximum number of batches and a maximum time. Start with 200 batches (200 million operations at most) and 60 seconds, and check both values with real files. The time is checked between batches, so one slow batch can exceed it.
- The total text and number of entries of all batches also need a limit, because the current limits apply to one value.
- Nothing is stored until the last batch is complete. All entries then go through the current date check and cleaning, and into one transaction. A failure in batch 7 therefore leaves the journal unchanged, and a second try makes no duplicates.
- A batch that hits the limit gives the error of part A.

### D1: Part B now or later?

Recommendation: **do part A in TODO-0193 now, and make part B a separate TODO.** The only known script that needs batches is the toolittle importer, which is not published (TODO-0191). Part B adds a public contract that must stay stable. Do it when that importer is published, or when a second script hits the limit.

## Not verified

- Real export files: none are in the repository, and the toolittle sample is private.
- The prototype did not test the proposed limits for the complete import (200 batches, 60 seconds). They are starting values.
- Times come from one desktop computer and one run each. Operation counts do not depend on the computer.
