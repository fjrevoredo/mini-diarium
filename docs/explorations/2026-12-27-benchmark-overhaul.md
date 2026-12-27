# Exploration: Benchmark overhaul and release snapshots

- Status: v2, reviewed (2026-12-27). One review round by Gemini Neon, see "Review disposition"
- Question: Which benchmarks do we keep, add and remove, and how do we record performance for each released version?
- Started from: "do a whole overhaul … which metrics are still relevant, missing, should be removed … snapshots of the metrics on the tagged versions"

## Resume here

- Decisions D1 to D6: all accepted by the maintainer (2026-12-27).
- The work continues in the [plan](../plans/2026-12-27-benchmark-overhaul-and-release-snapshots-plan.md). Its task statuses show the progress.
- The lost results are saved on `gh-pages` in `benchmarks/legacy/recovered-ci-results.json`.

## Scope and assumptions

- In scope: the Rust and Vitest benchmarks, `benchmark.yml`, the report page, history for each release.
- Out of scope: making the app faster.
- Assumptions:
  - The report page stays public on GitHub Pages. Only the maintainer can decide otherwise.
  - Shared runners get different CPUs. The logs do not record the CPU, but F7 is strong evidence: the same code was fast on some runners and slow on others, as its CPU check predicts. Step 1 records the CPU model and its flags.

## Summary

The dashboard has been mostly blind since August: the numbers are measured, but the parser drops them. Fix that first. Then replace the 26 microbenchmarks, which mostly time functions that the user never waits for, with about 14 that follow user actions. Record one permanent snapshot for each release, measured against the previous release and a fixed anchor release **on the same runner in the same job**. The new suite uses only the core crate, so it does not build Tauri. A trial with v0.7.0 and v0.11.0 worked (F8). All releases from v0.4.14 to v0.11.0 can get a history from data that exists today.

## Findings

### F1. The published results are incomplete, and the job stays green

- `data.js` on `gh-pages` holds 422 runs, but only 247 have the core Rust results. The last complete run is `d3e785b8` (2026-12-13). The page then shows old Rust values under a new "Last updated" date.
- Cause, confirmed in the log of run 52128128829, the Criterion source and the `rust-cache` source:
  1. `Swatinem/rust-cache` saves `target/` but removes files from folders that are not build profiles. `target/criterion/**` comes back as empty folders.
  2. Criterion finds the folder of an earlier result, but not `sample.json`. It prints `Criterion.rs ERROR` to **stdout** (`criterion-0.8.2/src/macros_private.rs:36`), in the middle of the `test … bench:` line.
  3. `github-action-benchmark` does not recognise the broken line and drops the result.
- The workflow appends `ci_pipeline_duration` after the run, so the output is never empty and nothing fails.
- The complete runs are the runs without a usable cache.
- The pipeline work of December counted the benchmark names in the log, not in `data.js`, so it did not see this.

### F2. The lost results can be recovered

- 127 complete runs (126 commits) from 2026-10-04 to 2026-12-27 were read from the CI logs. 8 of these commits already have complete results in `data.js`. Older logs have expired.
- Together with `data.js`, 365 commits have Rust results. Every release from v0.4.14 can be mapped to one:

| Releases | Source |
|---|---|
| v0.4.14 to v0.6.6 | `data.js`, exact commit |
| v0.7.0, v0.7.3 | `data.js`, earlier commit with the same Rust code. v0.7.0, v0.7.1 and v0.7.2 share one data point |
| v0.7.1, v0.7.2 | `data.js`, earlier commit. 1 and 2 Rust files differ, so mark them as approximate |
| v0.7.4 to v0.9.0, v0.10.1 | Exact commit (logs; v0.9.0 also in `data.js`) |
| v0.10.0, v0.11.0 | Logs, earlier commit with the same Rust code |
| v0.1.2 to v0.4.13 | No timing data. Installer sizes exist, except for v0.4.9. v0.1.0, v0.1.1 and v0.4.9 have no GitHub release |

### F3. Several benchmarks do not measure what the page says

| Benchmark | Page or comment | Fact |
|---|---|---|
| `db_update_entry` | "The real auto-save path" | Auto-save calls `save_editor_entry` (`commands/entries.rs`), which also reads image references, counts words and links images. The benchmark skips these |
| `db_get_all_entries` | "Used by JSON and Markdown export" | Exports now read one entry at a time (`export/run.rs`). Print (`commands/export.rs:23`) and the word count repair (`recalculate.rs:25`) still use it |
| `db_get_entries_by_date` | "The primary read path" | It runs on a journal with **one** entry, so it cannot show a missing index |
| `ci_pipeline_duration` | "Lint, test, build, e2e end-to-end" | It times only the benchmark job itself (`JOB_STARTED_EPOCH` in `benchmark.yml`) |
| `backup_snapshot/*` | Not on the page | The file size is part of the name. It changed two times, so one series became three |
| `markdown.bench.ts`, `wordcount.bench.ts` | Local only | Never stored. `bun run bench` without `--reporter=verbose` showed no numbers here. It also runs the copies in `.claude/worktrees/` |

### F4. Results from different runs are not comparable

One group of 10 runs has **identical Rust code** (`51baa155` to `fae0e3c6`). The slowest and the fastest result still differ this much:

| Benchmark | Slowest / fastest | The same, after division by the encryption result |
|---|---|---|
| `db_search_entries/3650` | 1.70 | 1.25 |
| `db_update_entry` | 1.93 | 1.26 |
| `cipher_encrypt/10240` | 1.81 | (reference) |

- Criterion reports about 1% deviation inside one run, so the noise is between machines. Division by a reference helps, but 25% stays.
- So a release that is 20% slower cannot be seen today. The 200% alert finds only disasters.
- Real changes are hidden in this noise. The search result (divided by the encryption result) went up 34% on 2026-12-14 with the search rewrite, and down 31% on 2026-12-23, when no search file changed. Nobody saw either change. The cause of the second one is not known. A different layout of the compiled code is possible.

### F5. The thresholds do not help

- `count_words_plain_500w` has a target of 1 µs and takes about 6 µs, so it is always "critical".
- `db_get_entries_by_date` has a target of 1 ms and takes about 13 µs. A result 70 times slower stays green.
- One threshold has a real meaning: search in 3,650 entries under 150 ms (the design gate). It is at 98 ms median.

### F6. Important paths have no benchmark

The timeline list, export, import, opening a journal, search without a hit, and saving an entry with pictures have none. There is also no number for installer size, frontend bundle size, memory or app start.

Installer size alone shows events that nobody tracked:

| MiB | v0.4.14 | v0.7.6 | v0.8.0 | v0.10.0 | v0.10.1 | v0.11.0 |
|---|---|---|---|---|---|---|
| Windows `.msi` | 9.9 | 15.5 | 11.3 | 10.3 | 10.3 | 11.5 |
| Linux AppImage | 79.7 | 90.4 | 86.2 | **15.8** | 85.0 | 86.3 |

The 15.8 MiB file is the broken v0.10.0 AppImage that did not contain the app. A size check would have shown it before the release.

### F7. A test of the paired method found a real slowdown in v0.6.2

Three old versions ran one after the other on this Windows PC, with their own benchmark files and thin LTO:

| Encrypt 10 KB | v0.4.14 | v0.6.2 | v0.7.4 |
|---|---|---|---|
| This PC | 5.6 µs | **25.5 µs** | 3.5 µs |
| CI, stored result | 12.7 µs | **40.9 µs** | 6.5 µs |

- **Cause (read in the crate sources):** `c386b68a` (2026-07-07) updated `aes-gcm` to 0.11.0, which brought `polyval` 0.7.1. That version uses the fast hardware path only if the CPU has `vpclmulqdq`. `cpufeatures` 0.3.0 reports this feature only on CPUs with AVX-512. All others used the slow software path, also this new PC (i5-12600KF: it has `vpclmulqdq`, but no AVX-512).
- `1eb5ccfd` (2026-07-21) brought `polyval` 0.7.3, which asks only for `avx` and `pclmulqdq`. The problem ended by accident.
- This explains why CI changed between about 5 and 46 µs at that time.
- The effect for users was small (microseconds), but a much slower encryption was in a release and nobody knew.
- **Limit of the method:** on a runner with AVX-512, a snapshot does not show this problem. So each snapshot records the CPU flags.
- Each version ran two times. The encryption results repeated within 5%. "Read 500 entries" did not: v0.4.14 took 0.52 and 1.10 ms, v0.7.4 took 0.54 and 2.50 ms, with the same programs. The PC was in use and the samples were short (2 s). So P2 runs the versions in turns for each benchmark, not for the complete suite.

### F8. A trial of the new design worked

A small suite in its own crate, which uses only `mini-diarium-core`, was put into v0.7.0 and v0.11.0. The versions ran in turns for each benchmark, 3 passes, on this PC, with the full LTO of the release build:

| Benchmark | v0.11.0 / v0.7.0, each pass | Median |
|---|---|---|
| `calendar/dates` | 1.042, 1.040, 0.984 | 1.04 |
| `crypto/encrypt_10k` | 1.032, 0.988, 1.009 | 1.01 |
| `search/all_match` | 0.932, 0.939, 0.960 | 0.94 |
| `search/no_match` | 1.110, 1.079, 1.103 | **1.10** |

- The passes of one benchmark agree within 6%, with samples of only 1 second.
- **It already found something:** a search without a hit is about 10% slower in v0.11.0 than in v0.7.0. No benchmark covers this today.
- The build took 82 s (v0.7.0, full LTO; 65 s with thin LTO) with 8 threads. The old benchmarks took 14 to 15 minutes, but three builds ran together on a busy PC, so the two numbers are not directly comparable.
- The root `Cargo.toml` already includes `crates/*`, so an old tag needs no manual change. `Cargo.lock` only got the new crate, so each version keeps its own dependencies. This matters: F7 was a dependency problem.
- One API difference appeared: v0.11.0 gives `insert_entry` only with the feature `test-support`.

### F9. The A/A test on hosted runners passed

v0.11.0 was compared with itself in 5 separate GitHub jobs (run 52177066900, 2026-12-27):

- 69 of the 70 median ratios are inside ±5%. The one outside is `calendar/dates` with 0.949. The largest spread between the passes of one job is 1.054, so no result was noisy.
- All 14 metrics have at least 4 good jobs of 5, so all of them can give an alert.
- A comparison of `master` with the latest release takes 8 min 36 s, a release snapshot with three versions 12 min 23 s. `/dev/shm` had 7.9 GiB free.
- The table with all ratios is in Task 3.2 of the [plan](../plans/2026-12-27-benchmark-overhaul-and-release-snapshots-plan.md).

## Requirements

| ID | Requirement | Kind | Source |
|---|---|---|---|
| R1 | One permanent result set for each released version | gate | user |
| R2 | No external service, and no network in the benchmark programs. CI may read the file sizes of our own releases | gate | `PHILOSOPHY.md`, principle 3 |
| R3 | Cipher operations and DB reads and writes keep Criterion benchmarks. No benchmark blocks CI | gate | `PHILOSOPHY.md`, principle 3 |
| R4 | A change of 10% between releases is visible and not runner noise. A metric that cannot do this is shown, but gives no alert | criterion | F4 |
| R5 | Each metric belongs to something the user waits for, or to a security-relevant path | criterion | user ("still relevant") |
| R6 | A missing result is an error, never silent | criterion | F1 |
| R7 | History for old releases | criterion | user ("long term") |
| R8 | Simple: few moving parts | criterion | default |

## Metric proposal

26 Rust benchmarks, 1 CI metric and 4 local frontend benchmarks become 14 Rust benchmarks and 2 size metrics.

### Remove

| Metric | Reason |
|---|---|
| `auth_argon2/wrap_master_key` | Same KDF work as unlock |
| `cipher_*/1024`, `cipher_*/102400` | They move with the 10 KB result |
| `db_insert_entry`, `db_delete_entry` | One user action, under 0.1 ms |
| `db_get_all_entry_dates/100`, `/500` | Replaced by one result at 3,650 entries |
| `db_get_all_entries/*` (4) | Not the export path any more (F3). The new export benchmark replaces them |
| `db_search_entries/500`, `/1000` | Linear, so 3,650 tells the same |
| `count_words_*` (2) | About 6 µs, and part of every save |
| `backup_snapshot/small` | Noisy, and no user impact |
| `ci_pipeline_duration` | Wrong meaning (F3). GitHub keeps the real workflow times |
| `markdown.bench.ts` | A single import action, never stored |

### Keep or change

| New name | From | Change |
|---|---|---|
| `crypto/encrypt_10k`, `crypto/decrypt_10k` | `cipher_*/10240` | Name only. Also the machine reference |
| `journal/unlock_password` | `unwrap_master_key` | Time the complete `open_database`, with the KDF. File in memory (see below) |
| `entry/save_text` | `db_update_entry` | Call `save_editor_entry`. Database in memory, as now |
| `entry/load_day` | `db_get_entries_by_date` | 3,650 entries in the journal |
| `calendar/dates` | `db_get_all_entry_dates` | 3,650 entries |
| `search/all_match` | `db_search_entries/3650` | Name only. Keeps the 150 ms gate |
| `backup/text`, `backup/images` | `backup_snapshot/large`, `image_heavy` | Fixed names. Size becomes a separate field. A clean folder for each sample, because old snapshots change the work. `images` gets real pictures: today it is only long text |

### Add

| New name | Reason |
|---|---|
| `journal/open_device_key` | Opening without the KDF, so our own code is visible (Argon2id hides it in `unlock_password`). Each opening also writes `last_used` to the file |
| `entry/save_image` | Save an entry with a **new** picture: decode, make the thumbnail, encrypt, store. A picture that is already stored costs almost nothing |
| `timeline/list` | Decrypts title and preview of all 3,650 entries when the view opens |
| `search/no_match` | The common case of a rare word. It scans everything on the slower code path, because the limit of 200 results is never reached. F8 shows a change here |
| `export/json` | The real streaming export. History starts at v0.11.0 |
| `size/installers` | One value for each release file, from v0.1.2 |
| `size/frontend` | JavaScript and CSS of `dist/`, for start time. `release.yml` already builds it, so it only reports the size. No history for old releases |

`wordcount.bench.ts` stays as a local tool, because it runs while the user types. Limit `bench` to `src/`.

**Later, not in the first version:** import and Markdown export (only to keep the first version small), app start, unlock to editor ready, typing delay and peak memory. The last four need the real app through the E2E harness. That harness runs on Linux and Windows only, and its selectors change between versions. Start them when the first version works.

One journal of 3,650 entries, built once in code, serves all read benchmarks. This also makes the run shorter.

Benchmarks that use files write to a RAM disk (`/dev/shm`), because the disk of a shared runner is not our code. The disadvantage: they do not show the real cost of a disk write.

## Comparison

| | R1 | R4 | R6 | R7 | Moving parts | Effort (my estimate) |
|---|---|---|---|---|---|---|
| Status quo | ✗ | ✗ | ✗ | ✗ | 1 workflow, 1 page | none |
| P1 Repair | ✓ | ✗ | ✓ | ✓ rough | the same | small |
| **P2 Paired release snapshots** | ✓ | ✓ | ✓ | ✓ clean | + 1 script, 1 workflow, 1 small crate | medium |
| P3 P2 and instruction counts | ✓ | ✓ best for CPU work | ✓ | ✓ | + Valgrind, `gungraun`, a second suite | large |

R2 and R3 pass for all.

## Recommendation

**Staged: P1 now, then P2.** P1 stops the data loss and saves the old results before they expire. Only P2 meets R4, which is the purpose of a long-term view. Choose P3 only if P2 still gives false alarms, or if you want a check on each pull request.

## Decisions

| ID | Question | Recommended | User answer |
|---|---|---|---|
| D1 | Which proposal? | P1, then P2 | Yes (2026-12-27) |
| D2 | Accept the metric list? | Yes | Yes (2026-12-27) |
| D3 | How far back does the clean re-measurement go? | v0.7.0 (13 releases). Older ones keep the rough values and the sizes | Yes (2026-12-27) |
| D4 | What happens to the old series? | Freeze it as "Legacy" on a second tab. Do not mix it with new results | Yes (2026-12-27) |
| D5 | Is a slow result a release blocker? | No. Show it in the release runbook, and the maintainer decides | Yes (2026-12-27) |
| D6 | Do pushes to `master` still run benchmarks? | Yes, compared with the latest release. Alert at 25% | Yes (2026-12-27) |

---

## P1: Repair

- **How it works:**
  - Set `CRITERION_HOME` to a folder outside `target/`, so that the cache cannot touch it.
  - Check that every expected name has a result, and fail the job if one is missing.
  - Merge the recovered runs into `data.js` by commit, without duplicates.
  - Record the CPU model and flags.
  - No new page here, because P2 replaces it. If you choose P1 only, add release markers to the current page.
- **Pros:** small, and it saves the rough history of 34 releases.
- **Cons:** the noise stays: up to 1.9 times for the same code (F4). The code also changed its method: v0.6.2 moved the write benchmarks to memory, and 2026-12-14 changed the LTO setting.
- **Stress test:** Criterion changes its text again → the name check fails the job → fix the parser. No silent loss.
- **Reversibility:** complete. Keep a copy of the old `data.js`.

## P2: Paired release snapshots

- **Summary:** each run measures two or three versions on the same machine, and stores the ratio and the absolute time.
- **How it works:**

```mermaid
flowchart LR
  T[Release published] --> W[benchmark-release.yml]
  W --> B[Build the suite for: new, previous, anchor]
  B --> R[Same runner, for each benchmark:<br/>new, previous, anchor. 3 passes]
  R --> J[releases/vX.Y.Z.json<br/>never overwritten]
  J --> P[Report page: Releases tab]
```

  - **Anchor:** v0.11.0. Each release is compared directly with it, so small errors do not add up over many releases. The long-term chart shows "anchor = 100".
  - **Order:** the versions run in turns for each benchmark, so the runs that we compare are seconds apart. Three passes, and the order changes in each pass. The result is the median of the three ratios, so one disturbed pass does no damage.
  - **Same suite for all versions:** the benchmarks move from `src-tauri/benches/` to a small crate that uses only `mini-diarium-core`. The script copies this crate into the checkout of the old tag. The core API changed between versions, so all calls go through one small adapter file, with one variant for each API change. A metric that an old tag cannot support gives "not available", not a failure.
  - **Snapshot content:** version, commit, date, CPU model and flags, OS, Rust version, suite version, and for each metric the median, the confidence interval and the two ratios. Also the installer and frontend sizes.
  - **Build settings:** full LTO for every version, as in the program that users get. Each version uses its own Rust version and its own `Cargo.lock`. So a compiler or dependency update counts as a change of that release, and the anchor stays the same.
  - **Source of the numbers:** the JSON files of Criterion (median), not its text output. Each pass has its own folder. This removes the cause of F1.
  - **Changed benchmark:** it gets a new name, and the anchor is measured again. Never change the meaning of an existing name.
  - **Trigger:** `release.yml` starts it with `gh workflow run` after publication, with `continue-on-error: true` as for the Microsoft Store. A benchmark failure cannot stop a release. A manual start with a tag does the backfill.
  - **Pushes to `master`:** the same script with two versions, `master` and the latest release. This replaces the 200% alert.
  - **Backfill:** v0.7.0 to v0.10.1, one job for each release. Each job also measures the anchor, so this is the same workflow as for a new release.
- **What it needs:** one script, one new workflow, a new page. The page can lose about half of its code: the texts and thresholds of the removed benchmarks. Keep the 150 ms search gate as the only fixed threshold.
- **Ongoing maintenance:** when the core API changes, the suite may need an adapter for the anchor. If that costs too much, set a new anchor and link the two with one paired run.
- **Pros:** meets R4 and R7. One method for releases and for `master`.
- **Cons:** two or three builds in each run. These are small, because Tauri is not built. The first version does not cache old programs. A cache would add problems (it expires after 7 days without use, and depends on the OS). Add it only if the time check fails.
- **Stress test:**
  - The runner is disturbed during the run → the three ratios differ too much → mark the metric as "noisy" and repeat the job.
  - The anchor does not compile any more → the job reports it → set a new anchor and link the two with one paired run.
  - Two jobs write to `gh-pages` together → the push fails → get the new state and try again. Each snapshot is a separate file, so there is no conflict.
- **Reversibility:** delete the workflow. The JSON files stay readable.
- **Known limits:**
  - A change that does not touch a function can still move its result by some percent, because the compiler arranges the code differently (possible cause in F4). So an alert is a reason to look, not a proof.
  - When two releases are compared through the anchor, the errors of both add up. For a decision about two releases, measure them directly as a pair.

## P3: P2 and instruction counts

- **How it works:** `gungraun` (the new name of `iai-callgrind`, 0.20.2, crates.io, 2026-12-27) runs the CPU benchmarks in Valgrind and counts instructions.
- **Pros:** public reports give under 1% variation on shared runners. This is precise enough for a check on each pull request.
- **Cons:** a second suite and tool. Linux only. It does not see disk time. Fewer instructions are not always faster. For Argon2id and AES the count says little about real time.
- **Fit:** R8 ✗. Add it only when P2 is not enough.

## Screened out

| Option | Reason |
|---|---|
| CodSpeed, Bencher Cloud | External service (R2) |
| Self-hosted GitHub runner at home | A public repository can run foreign code on it, and it must be on for each release |
| Divide all results by a reference benchmark | About 25% noise remains (F4) |
| Results in the main repository | A bot commit for each run. `gh-pages` already does this job |

## Plan seeds

1. **Repair (P1):** move the Criterion folder, add the name check, import the recovered runs, correct `benchmarks/CLAUDE.md`.
2. **New suite** in its own crate: the metric list, with one shared journal.
3. **Pair script and snapshot format**, with tests.
4. **Release workflow and backfill** from v0.7.0. Add the step to the release runbook.
5. **New report page:** Releases tab first, then `master`, then Legacy.
6. **Remove** the old benchmarks and thresholds.

Feasibility checks before step 3:

- **A/A test:** compare v0.11.0 with itself in 5 separate jobs → pass for each metric when all 5 median ratios stay inside ±5%. A metric that fails gets more samples, or gives no alert. This is the most important check: R4 depends on it.
- **Old tags:** a trial with 4 metrics passed (F8). Build the complete suite on v0.7.0 → pass when all metrics except `export/json` run with the adapter. Known differences: `save_editor_entry` does not exist in v0.7.0 and v0.9.0 (use `update_entry_with_images`), `BackupContext` was built in a different way, `run_export` does not exist in v0.10.1 or earlier, `open_database` takes `SafetyBackupsDir` from v0.11.0, and `insert_entry` needs `test-support` in v0.11.0.
- **Time:** a pair on `master` with both builds → pass when it takes 12 minutes or less.

Rollback: restore `benchmark.yml` and the old page. The `gh-pages` history keeps all data.

## Checks done

- Read all benchmark files, the workflow, the page, and `data.js` at `0d7524f3`.
- Read the logs of 131 benchmark runs. 127 were complete.
- Checked with `git grep` that the functions behind the read benchmarks exist in v0.7.0 and later. A trial suite with 4 metrics compiles and runs on v0.7.0 and v0.11.0 (F8).
- Build of the old tags with their own benchmark files: v0.4.14, v0.6.2 and v0.7.4 all build with Rust 1.95 on Windows and run (F7). Each build took 14 to 15 minutes, but three ran at the same time on a busy PC, so this is not a CI estimate.

- Compared the results of 25 groups of runs with identical Rust code (F4).
- CI run time of the new design, the RAM disk, and the A/A test (F9).

## Review disposition

Reviewer: Gemini Neon, 2026-12-27. Verdict: "revise", with the direction confirmed. Each finding was checked before the decision.

| ID | Severity | Finding | Decision | Change |
|---|---|---|---|---|
| H1 | high | Use a crate that needs only the core | accept, proved by a trial | P2, F8 |
| H2 | high | LTO, cache, OS, toolchain and push problems in CI | partly | Full LTO and own toolchain for each version. No program cache, so cache and OS pinning are not needed. No shared concurrency group: GitHub keeps only one waiting job for each group, so a push could cancel a waiting snapshot. Push again instead |
| H3 | high | F4 mixes noise and real changes | accept | F4 uses runs with identical code. One pair that the reviewer proposed (`770bed59`, `77f934c1`) was not usable: 132 files differ |
| H4 | high | Real cause of the v0.6.2 slowdown | accept, corrected | F7. The reviewer blamed older CPUs. The real condition is AVX-512 |
| H5 | high | Order of the runs and A/A test are too weak | accept | 3 passes in turns, 5 separate jobs, no alert for noisy metrics |
| M1 | medium | `open_device_key` measures the disk | accept, extended | RAM disk for all file metrics |
| M2 | medium | `save_image` is not clear | accept | New picture. Save metrics in memory |
| M3 | medium | Backup test data is wrong | accept | Real pictures, clean folder |
| M4 | medium | Backfill in one job, second frontend build | accept | One job for each release. Size from `release.yml` |
| M5 | medium | Criterion files, missing API difference | accept | P2, feasibility checks |
| M6 | medium | Wrong reason to delay import | accept | Text corrected |
| M7 | medium | `continue-on-error`, path, duplicates | accept | P1, P2 |
| L1 | low | Small fact errors | accept | F2, F3, F6, metric list, R2 |
| L2 | low | No new page in P1 | accept | P1 |
| – | – | Four more decisions for the maintainer | partly | They have a clear best answer, so they are part of P2 |

## Sources

- [Live page](https://fjrevoredo.github.io/mini-diarium/benchmarks/) and its `data.js` (checked 2026-12-27)
- [rust-cache `cleanup.ts`](https://github.com/Swatinem/rust-cache/blob/v2/src/cleanup.ts) — removes files from non-profile folders (checked 2026-12-27)
- `criterion-0.8.2/src/macros_private.rs:36` — errors go to stdout
- `polyval` 0.7.1 and 0.7.3 `src/backend/intrinsics/x86.rs:34`, `cpufeatures-0.3.0/src/x86.rs:142` — cause of F7
- [Gungraun guide](https://bencher.dev/learn/benchmarking/rust/gungraun/) and the crates.io entry (checked 2026-12-27)
- Runner noise, reports from other projects and not from GitHub (search summaries, checked 2026-12-27): [okane #625](https://github.com/xkikeg/okane/issues/625), [mkvdup #254](https://github.com/stuckj/mkvdup/issues/254), [hotpath.rs](https://hotpath.rs/blog/rust-performance-benchmarking)
- [Pipeline optimization proposal](2026-12-13-pipeline-optimization-proposal.md) and its decisions DEC-018, DEC-019, DEC-023 in `docs/archive/`
