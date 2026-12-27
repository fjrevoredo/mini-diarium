# Benchmark overhaul and release snapshots

## Metadata

- Plan Status: IN PROGRESS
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

- Updated: 2026-12-27 22:07 UTC
- State: The new suite, scripts, workflows, page and documentation are committed on feat/benchmark-snapshots (not pushed). The A/A test passed. PR 456 (repair of the old workflow) is green and waits for the merge. After it: finish 1.3, rebase, then set 4.3, 4.4 and 4.5 to COMPLETED.
- Green / Red: pre-commit 17/17 before the last documentation commits
- Next runnable: 1.3
- Live environment: worktree D:/Repos/scratch/fenmark-gh-pages (fix/benchmark-data-loss); scratch D:/Repos/scratch/fenmark-bench-salvage and fenmark-bench-harness
- Next IDs: Task 1.4; DEC-004
- Risks: The rebase will have conflicts in benchmark.yml and benchmarks/CLAUDE.md. The automatic start from release.yml is visible only at the next release
- Stop: gate — The maintainer merges PR 456, and gives the OK to push feat/benchmark-snapshots and open its PR

## Context For A Clean Session

- Repository: worktree `D:\Repos\fenmark-benchmarks`, branch `explore/benchmark-overhaul`, at `02d36cd2` (`origin/master` on 2026-12-27). Two untracked files: this plan and the exploration. The main checkout is `D:\Repos\mini-diarium`; do not work there.
- Design document, reviewed, decisions D1 to D6 all accepted: [exploration](../explorations/2026-12-27-benchmark-overhaul.md). Findings are cited below as F1 to F8, requirements as R1 to R8. Read it before Milestone 2.
- Stack: Rust 1.95 (`rust-toolchain.toml`), Criterion 0.8.2, Node (`node:test`) for scripts, GitHub Actions, GitHub Pages from the branch `gh-pages`.
- Exact commands (repository root):
  - Test: `cargo test --workspace`, `bun run test:scripts`, `bun run test:run`
  - Lint: `cargo clippy --workspace --all-targets -- -D warnings`, `bun run lint`
  - Build: `cargo build --workspace`, `bun run build`
  - Full gate: `bun run pre-commit`
- Local material (created for this work, no backup):
  - `D:\Repos\scratch\fenmark-bench-salvage\salvaged.json`: results of 131 CI runs, 127 complete. Fields: `run`, `start`, `sha`, `benches{name:{ns,dev}}`.
  - `D:\Repos\scratch\fenmark-bench-harness\v070\crates\fenmark-bench`: the trial crate of F8.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| The parser drops results, the job stays green | Criterion prints an error into the result line, because the cache restores empty `target/criterion` folders | F1; `criterion-0.8.2/src/macros_private.rs:36` |
| A failed `cargo bench` can stay hidden | It is piped to `tee` without `pipefail` | `.github/workflows/benchmark.yml`, step "Run benchmarks" |
| Expected results | 26 Rust benchmarks and `ci_pipeline_duration` in a complete run | `salvaged.json` (26) and complete entries of `data.js` (27) |
| All 126 recovered commits are already in `data.js` | 115 with 1 result, 1 commit two times, 2 with 4 results, 8 complete | Comparison of `salvaged.json` with `origin/gh-pages:benchmarks/data.js` |
| A new crate needs no change in the root manifest | `members = ["src-tauri", "crates/*"]`, also in v0.7.0 and v0.11.0 | `Cargo.toml`; F8 |
| A benchmark crate that uses only the core builds in old tags | v0.7.0 in 82 s, v0.11.0 also works | F8 |
| `save_editor_entry` | From v0.10.0. Before: `update_entry_with_images` | `git grep "fn save_editor_entry" v0.9.0 v0.10.0 -- crates` |
| `BackupContext::user`, `run_export` | From v0.11.0. Before: struct literal, no streaming export | `git grep "fn user(\|fn run_export" v0.10.1 v0.11.0 -- crates` |
| `open_database*` accept a `PathBuf` in all versions | v0.11.0 needs the feature `test-support` for it | `crates/mini-diarium-core/src/backup/directories.rs` (`mod fixtures`) |
| Equal pictures are stored once | Fingerprint of the bytes | `crates/mini-diarium-core/src/db/queries/images/storage.rs:119-128` |
| Release dispatch pattern | `gh workflow run ... --ref master --field tag=...`, with `continue-on-error` for the Microsoft Store | `.github/workflows/release.yml:441-448` |
| Tests of scripts must be directly in `scripts/` | `*.test.mjs` | `scripts/run-script-tests.mjs` |
| Rule set of `master` | Pull request, no deletion, no force push | `gh api repos/fjrevoredo/mini-diarium/rules/branches/master` |
| `[workspace.lints]` | Missing in v0.7.0 to v0.7.4, present from v0.7.5 | `git show <tag>:Cargo.toml` |
| `test-support` and `read_content_counts` | In all 13 releases from v0.7.0 | `git grep` in each tag |
| A picture gets a separate thumbnail only when an edge is above 224 px | `db/queries/images/thumbnail.rs:12,36` in the core crate | Read |
| Backups keep 200 MiB of the disk free | The space check adds this reserve | `crates/mini-diarium-core/src/disk.rs:10` |
| `plugin::builtins` is private | Use `PluginRegistry::new`, `register_all` and `find_exporter("builtin:json")` | `crates/mini-diarium-core/src/plugin/` |
| Criterion calls the closure of `bench_function` again for each warm-up step and sample | Setup in the closure runs many times, and a `static` never drops | `criterion-0.8.2/src/routine.rs` |
| Shape of `data.js` | `entries["Benchmark"][n].benches[]` = `{ name, value, range: "± <dev>", unit: "ns/iter" }` | `origin/gh-pages:benchmarks/data.js` |
| Each toolchain step needs an explicit `toolchain:` that agrees with `rust-toolchain.toml` | Checked by `bun run check:rust-toolchain` | `scripts/check-rust-toolchain-sync.mjs` |
| `release.yml` finds dispatched runs by `RELEASE_AUTOMATION_TAG` in the log | Printed by the four channel workflows | `scripts/release-channels.mjs:18` |

### Data files on `gh-pages/benchmarks/`

Each file has `schema: 1`. Times are in nanoseconds, sizes in bytes.

| File | Content | Writer |
| --- | --- | --- |
| `releases/vX.Y.Z.json` | `version`, `suite`, `measuredAt`, `runUrl`, `runner { os, cpu, flags }`, `anchor`, `previous` (or `null`), `versions { <version>: { commit, date, rust } }`, `frontend { js, css }` (or `null`), `metrics { <name>: { group, bytes?, values { <version>: { median, low, high } }, ratios { <version>: { median, passes[3] } }, noisy } }` | Release workflow, one time only |
| `releases/index.json` | Sorted list of the versions that have a snapshot. Always made again from the folder | Release workflow |
| `master.json` | `runs[]`, newest last: `commit`, `date`, `runUrl`, `cpu`, `release`, `metrics { <name>: { median, ratio, noisy, alert } }`. Only the newest 500 runs stay | `master` workflow |
| `sizes.json` | `releases { <version>: { <asset name>: bytes } }`. Always made again for **all** releases from the GitHub API | Release workflow |

A key in `ratios` is the other version (the previous release or the anchor). A ratio is measured version / other version, so a value above 1 means that the measured version is slower.

### Hard constraints

1. Do not lose `salvaged.json` before Task 1.1 is complete — GitHub deletes the source logs, so it is the only copy.
2. No benchmark program may use the network, and no benchmark result may block CI — `PHILOSOPHY.md` principle 3 forbids both.
3. Do not edit `PHILOSOPHY.md` without the explicit OK of the maintainer — root `CLAUDE.md`, Agent Workflow Rule 8. The proposed text is in Task 4.5.
4. Never overwrite a file `releases/vX.Y.Z.json` on `gh-pages` — R1 needs permanent snapshots.
5. Build each version with its own `Cargo.lock` and `rust-toolchain.toml` — a common lock file would hide a problem like F7.
6. Never change the meaning of an existing metric name — the long-term series would contain two different things.
7. No agent attribution in commits, pull requests or comments — rule of the maintainer.

## Goal

Each released version has one permanent, comparable performance snapshot, measured on the same machine as the previous release and a fixed anchor. Each push to `master` is compared with the latest release. A missing result is an error. The metrics follow what the user waits for.

## Scope

- Rescue of the old results and repair of the current workflow.
- New crate `crates/fenmark-bench` with 14 metrics, and 2 size metrics.
- Pair script, snapshot format, release workflow, new `master` workflow, report page.
- Snapshots for v0.7.0 to v0.11.0 (13 releases), installer sizes from v0.1.2.
- Removal of the old benchmarks. Documentation.

## Non-Goals

- Making the app faster. That includes the search without a hit, which was about 10% slower in v0.11.0 than in v0.7.0 (F8). If the backfill confirms it, add a TODO.
- Instruction counts (P3), import, Markdown export, app start, typing delay and memory.
- A cache for old benchmark programs.

## Assumptions

- The report page stays public.
- `github.token` with `contents: write` can push to `gh-pages`, as today (`benchmark.yml`, step "Publish custom report page").
- `/dev/shm` of the hosted runner has at least 350 MiB free: journal and backup with 40 MB of pictures each, plus the reserve of 200 MiB. Task 3.2 checks it.
- 25% stays the alert limit for `master`, also when the A/A test allows a lower one.

## Open Questions

None. D1 to D6 were answered with "yes to all" on 2026-12-27.

## Milestones

### Milestone 1: Repair And Rescue

- Status: TO BE DONE
- Purpose: Stop the data loss, and save the old results before the logs expire.
- Exit Criteria: `data.js` on `gh-pages` has the recovered results, and a new `master` run publishes 27 results.

#### Task 1.1: Put the recovered results on `gh-pages`

- Status: COMPLETED
- Depends On: none
- Objective: The 126 recovered commits have complete results in `benchmarks/data.js`, and the raw data is in the repository.
- Steps:
  1. Check that no benchmark run is active or waiting: `gh run list --workflow benchmark.yml` with `--status in_progress`, then with `--status queued` (empty output is correct).
  2. Make a temporary worktree of `origin/gh-pages` below `D:\Repos\scratch`.
  3. Copy the complete runs of `salvaged.json` to `benchmarks/legacy/recovered-ci-results.json`.
  4. With a script in the scratch folder, merge into `entries["Benchmark"]` by commit ID: add the missing results to the existing entry, in the record shape of "Repository facts". Do not add a name that the entry already has. Do not change complete entries, and keep the order. `0959dd69` has two entries and two runs: merge them one to one, in time order. Keep the format `window.BENCHMARK_DATA = {...}`.
  5. Commit: `chore(benchmarks): restore results that the parser dropped`.
  6. **Gate:** show the maintainer the counts before and after.
  7. After the OK, fetch `gh-pages` again and repeat step 1. If the branch moved, do the merge again on the new state. Never force the push.
- Validation: the script reports the same number of entries before and after (422 on 2026-12-27), no lost or changed result, 27 unique names in each merged entry, and 247 + 119 = 366 complete entries (plus complete entries of new runs). After the push, the live page shows values for `db_search_entries/3650` after 2026-12-13.
- Notes: Rollback: revert the commit on `gh-pages`.

#### Task 1.2: Repair `benchmark.yml`

- Status: COMPLETED
- Depends On: none
- Objective: The current workflow cannot drop a result silently.
- Steps:
  1. Create the branch `fix/benchmark-data-loss` from `origin/master`.
  2. In "Run benchmarks": set `CRITERION_HOME` to a folder in `${{ runner.temp }}`, and use `set -o pipefail`.
  3. Add a step directly after it: fail unless exactly 26 lines match a complete bencher result line. Print the lines that do not match.
  4. Print the CPU model and flags from `/proc/cpuinfo` in the job summary.
  5. Correct the wrong text about `ci_pipeline_duration` and the auto-save benchmark in `benchmarks/CLAUDE.md` (F3).
  6. Add an "Internal" line to `CHANGELOG.md`.
  7. Commit: `fix(ci): keep all benchmark results`.
- Validation: run the check from step 3 on the saved log of run 52128128829 (broken): it must fail. Run it on a complete saved log: it must pass. Before the check, keep only the lines of the step "Run benchmarks" and remove the time stamps, because a downloaded log has a prefix on each line.
- Notes: Do not stage the exploration or this plan here; they belong to Task 2.1. The logs are in `D:\Repos\scratch\fenmark-bench-salvage\logs`. This check is temporary; Milestone 4 replaces the workflow.

#### Task 1.3: Merge and confirm

- Status: IN PROGRESS
- Depends On: 1.1, 1.2
- Objective: The repair works on `master`.
- Steps:
  1. **Gate:** ask for the OK to push the branch and open the pull request. The maintainer merges.
  2. Wait for the benchmark run on `master`. Start a second one by hand, because only a run with a restored cache proves the repair.
- Validation: in both runs, the newest entry of `data.js` has 27 results.
- Notes: None

### Milestone 2: New Suite

- Status: TO BE DONE
- Purpose: One suite that measures user actions and also compiles in old releases.
- Exit Criteria: All supported metrics run for the current code, v0.7.0, v0.9.0, v0.10.1 and v0.11.0.

#### Task 2.1: Crate with the read and crypto metrics

- Status: COMPLETED
- Depends On: none
- Objective: `crates/fenmark-bench` measures `crypto/encrypt_10k`, `crypto/decrypt_10k`, `entry/load_day`, `calendar/dates`, `timeline/list`, `search/all_match` and `search/no_match`.
- Steps:
  1. Create the branch `feat/benchmark-snapshots` from `origin/master`. Commit the exploration and this plan: `docs: plan the benchmark overhaul`.
  2. Create the crate: an empty library with `bench = false`, one bench target `suite` with `harness = false`, and Criterion with the same settings as `src-tauri/Cargo.toml:83`. The core dependency uses the feature `test-support`. Put **all** dependencies in `[dev-dependencies]`, so that `test-support` cannot reach the app build. Do not write `[lints] workspace = true`; a comment gives the reason (v0.7.0 to v0.7.4 have no `[workspace.lints]`).
  3. Build one shared journal of 3,650 entries, in memory. Create it one time, only when a selected benchmark needs it. Keep it in a local variable of the bench function, not in a `static` and not in the `bench_function` closure (see "Repository facts").
  4. Use the text and the query of `src-tauri/benches/db_bench.rs:146-173` for `search/all_match`, so that the 150 ms design gate keeps its meaning.
  5. Set the times: about 1 s warm-up and 2 s measurement for each metric.
  6. Commit: `feat(benchmarks): add a core-only suite`.
- Validation: `cargo bench -p fenmark-bench -- --list` shows 7 names. `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass. `cargo tree -p mini-diarium -e normal,features -i mini-diarium-core` does not show `test-support`. `cargo tree -p fenmark-bench -e normal,dev -i tauri` finds no package (it exits with an error, which is correct).
- Notes: Keep all code in `benches/`, not in `src/`. The coverage and CRAP gates count `crates/*/src/` (`scripts/check-diff-coverage.mjs:141-143`).

#### Task 2.2: Metrics that write

- Status: COMPLETED
- Depends On: 2.1
- Objective: The suite also measures `journal/unlock_password`, `journal/open_device_key`, `entry/save_text`, `entry/save_image`, `export/json`, `backup/text` and `backup/images`.
- Steps:
  1. `entry/save_*` use a database in memory. The other five use files in the folder from `FENMARK_BENCH_DIR`, or in a temporary folder when it is not set. Temporary folders must drop at the end, so do not keep them in a `static`.
  2. Add one real JPEG file to the crate, about 800×600 pixels and 100 to 200 KB, so that the thumbnail work is included. Make each copy unique (extra bytes at the end), because equal pictures are stored only once.
  3. `entry/save_image` replaces the picture of one fixed entry in each iteration. Prepare the unique `data:` URL outside the measured time.
  4. The backup metrics use `BatchSize::PerIteration` and a new empty target folder, which is removed after each iteration. `backup/images` uses real picture rows (about 40 MB). Give the journal size to Criterion as `Throughput::Bytes`.
  5. The fixtures check themselves with `read_content_counts(&db)?.images`, and stop the program when the number is wrong: the expected number for `backup/images`, and 1 after `entry/save_image`. If the old picture stays in the table after a replacement, delete it outside the measured time.
  6. `export/json` gets its exporter from `PluginRegistry` (see "Repository facts").
  7. `journal/unlock_password` and `backup/*` use `sample_size(10)`.
  8. Commit: `feat(benchmarks): measure journal, save, export and backup actions`.
- Validation: `--list` shows 14 names. A complete run gives 14 results. After the run, the temporary folder is empty. A wrong expected number (temporary change) stops the program.
- Notes: Setup and cleanup must be outside the measured time.

#### Task 2.3: Support for old releases

- Status: COMPLETED
- Depends On: 2.2
- Objective: The same crate compiles in every release from v0.7.0.
- Steps:
  1. Move all calls that changed into one adapter file. Select the variant with Cargo features: `api-v0-7` (v0.7.0 to v0.9.0), `api-v0-10` (v0.10.0, v0.10.1), and the current API as default.
  2. A metric that a variant cannot support is not registered: `export/json` before v0.11.0.
  3. Extract v0.7.0, v0.9.0, v0.10.1 and v0.11.0 with `git archive` below `D:\Repos\scratch`, copy the crate into them, build and run each metric once with short times.
  4. Commit: `feat(benchmarks): support releases from v0.7.0`.
- Validation: v0.7.0, v0.9.0 and v0.10.1 give 13 results, v0.11.0 gives 14. In each version, `Cargo.lock` only gets the new crate and its dependency list.
- Notes: Delete the build folders afterwards. If another metric cannot work in an old version, write a Decision Log entry.

### Milestone 3: Pair Script And Proof

- Status: TO BE DONE
- Purpose: Prove that the method meets R4 on the hosted runners before anything is published.
- Exit Criteria: The A/A result is recorded, and each metric is marked as "alert" or "information only".

#### Task 3.1: Pair script

- Status: COMPLETED
- Depends On: 2.3
- Objective: One command measures two or three versions and writes one JSON file.
- Steps:
  1. Create `scripts/benchmark-pair.mjs` and `scripts/benchmark-lib.mjs` (functions without side effects). The library holds the only list of the 14 names, and the names that each adapter does not support.
  2. For each version: extract the commit, copy the current crate into it, select the adapter features, build one time with full LTO (`CARGO_PROFILE_BENCH_LTO=true`) and the toolchain of that version. Use `cargo bench --no-run --message-format=json` to find the program, then start the program directly.
  3. Compare the `--list` output of each program with the list of the library. A difference in either direction is an error.
  4. For each metric, run the versions in turns with `--exact`. Three passes, with a different order in each pass. Each version and pass has its own `CRITERION_HOME`.
  5. Read `benchmark.json` (`full_id`, `throughput`) and `estimates.json` (`median`). Never read the text output.
  6. Each pass must end with exit code 0, the expected `full_id` and a finite positive median. If not, the script ends with an error and writes no file.
  7. Calculate the median of the three ratios. A metric is "noisy" when highest ratio / lowest ratio is above 1.10. Repeat it once.
  8. Write the result in the format of "Data files".
  9. Tests in `scripts/benchmark-lib.test.mjs`: order of the passes, median of ratios, noise mark (`[1.94, 2.00, 2.06]` is not noisy), missing result, unknown name, metric that is not supported, damaged Criterion file.
  10. Commit: `feat(benchmarks): compare versions on one machine`.
- Validation: `bun run test:scripts` passes, and the seven named cases exist. A local run of v0.11.0 against v0.10.1 gives a valid file.
- Notes: Task 3.2 can change the noise limit.

#### Task 3.2: A/A test on the hosted runners

- Status: COMPLETED
- Depends On: 3.1
- Objective: Know which metrics can show a change of 10%.
- Steps:
  1. **Gate:** ask for the OK to push a trial branch. It starts public CI jobs.
  2. Add a temporary workflow that starts on a push to this trial branch only. A manual start is not possible before the file is on `master`. It publishes nothing; it uploads the JSON files as artifacts.
  3. Run v0.11.0 against itself in 5 separate jobs, with `FENMARK_BENCH_DIR` in `/dev/shm`. Print the free space of `/dev/shm` first (at least 350 MiB).
  4. Run one normal pair (`master` against v0.11.0), and measure the total time.
  5. For each metric: at least 4 of the 5 jobs have a median ratio inside ±5% and are not "noisy" → "alert". If not, increase the samples and try once more. If it still fails → "information only".
  6. Write the result, with the spread of each job, in this plan and in the exploration. Put the group of each metric in `scripts/benchmark-lib.mjs`. Delete the temporary workflow and the trial branch.
- Validation: a table with 14 metrics, and 5 ratios with their spread for each. The normal pair takes 12 minutes or less.
- Notes: **Gate:** if more than 4 metrics fail, or `search/*`, `entry/save_text` or `crypto/*` fail, stop and ask the maintainer. If the time is too long, reduce the measurement time first, then prepare the backup journal one time as a file and copy it.
- Result (2026-12-27, run 52177066900, v0.11.0 against itself): all 14 metrics pass and stay in the group "alert". No metric was noisy in a job. Each cell is the median ratio and, in brackets, the spread (highest / lowest pass). Job 1 had a Xeon 8370C, the other four an EPYC 9V74.

  | Metric | Inside ±5% | Job 1 | Job 2 | Job 3 | Job 4 | Job 5 |
  |---|---|---|---|---|---|---|
  | `journal/unlock_password` | 5/5 | 0.997 (1.013) | 0.999 (1.003) | 1.010 (1.020) | 0.998 (1.004) | 0.999 (1.008) |
  | `journal/open_device_key` | 5/5 | 1.014 (1.026) | 1.000 (1.020) | 0.996 (1.034) | 0.995 (1.016) | 0.997 (1.023) |
  | `entry/load_day` | 5/5 | 1.005 (1.020) | 0.989 (1.013) | 1.029 (1.024) | 1.005 (1.009) | 1.004 (1.007) |
  | `entry/save_text` | 5/5 | 1.003 (1.018) | 1.007 (1.015) | 1.015 (1.033) | 0.994 (1.007) | 0.997 (1.008) |
  | `entry/save_image` | 5/5 | 0.999 (1.004) | 0.996 (1.004) | 1.008 (1.013) | 0.993 (1.014) | 0.988 (1.015) |
  | `calendar/dates` | 4/5 | 1.004 (1.005) | 0.994 (1.021) | 1.002 (1.020) | 1.033 (1.029) | **0.949** (1.039) |
  | `timeline/list` | 5/5 | 0.981 (1.015) | 1.005 (1.023) | 1.012 (1.017) | 1.035 (1.015) | 0.990 (1.016) |
  | `search/all_match` | 5/5 | 1.001 (1.007) | 1.005 (1.010) | 1.014 (1.020) | 1.001 (1.006) | 0.997 (1.008) |
  | `search/no_match` | 5/5 | 0.991 (1.017) | 0.977 (1.023) | 1.022 (1.028) | 1.004 (1.010) | 0.997 (1.019) |
  | `export/json` | 5/5 | 0.995 (1.004) | 0.997 (1.006) | 0.998 (1.022) | 1.010 (1.001) | 1.006 (1.007) |
  | `backup/text` | 5/5 | 0.991 (1.016) | 1.002 (1.015) | 1.008 (1.026) | 0.993 (1.003) | 1.003 (1.016) |
  | `backup/images` | 5/5 | 1.004 (1.005) | 0.997 (1.008) | 0.982 (1.036) | 1.004 (1.005) | 0.996 (1.042) |
  | `crypto/encrypt_10k` | 5/5 | 0.998 (1.008) | 1.001 (1.005) | 0.997 (1.054) | 1.000 (1.001) | 1.002 (1.002) |
  | `crypto/decrypt_10k` | 5/5 | 0.999 (1.011) | 1.000 (1.003) | 0.998 (1.007) | 0.999 (1.007) | 1.001 (1.007) |

- Times: the normal pair took 491 s (complete job 8 min 36 s). A release snapshot with three versions took 721 s (complete job 12 min 23 s). `/dev/shm` had 7.9 GiB free.

### Milestone 4: Publication

- Status: TO BE DONE
- Purpose: Automatic snapshots, `master` comparison and a page that shows both.
- Exit Criteria: All 13 releases have a snapshot on the live page, and a `master` push adds a comparison.

#### Task 4.1: Publish script

- Status: COMPLETED
- Depends On: 3.1
- Objective: Results reach `gh-pages` without loss when two jobs write together.
- Steps:
  1. Create `scripts/benchmark-publish.mjs`. It writes the files of "Data files", and it copies the report page to `benchmarks/index.html`.
  2. Procedure: get the newest `gh-pages`, add the result, create the index again, commit, push. When the push is refused, wait a random time and start again from the newest state, 5 times at most.
  3. Refuse to replace an existing release file. Do this check again in each attempt.
  4. Create `sizes.json` with one function that gets the list of all releases from the GitHub API. The same input always gives the same file.
  5. Keep only the newest 500 runs in `master.json`.
  6. Tests against a local bare repository: normal write, refused push and new attempt, existing release file, the page, the sizes function, the limit of 500 runs.
  7. Commit: `feat(benchmarks): publish snapshots safely`.
- Validation: `bun run test:scripts` passes, and the six named cases exist.
- Notes: Do not use one shared concurrency group for all writers: GitHub keeps only one waiting job for each group, so a push could cancel a waiting snapshot.

#### Task 4.2: Release workflow

- Status: COMPLETED
- Depends On: 3.2, 4.1
- Objective: Each release gets a snapshot automatically.
- Steps:
  1. Create `.github/workflows/benchmark-release.yml` with `workflow_dispatch` and the inputs `tag`, `frontend_js_bytes` and `frontend_css_bytes`. The last two are optional, have `type: string`, and must match `^[0-9]+$` when they are set. Check the format of the tag, and pass inputs only through environment variables.
  2. Safety: `if: github.ref == 'refs/heads/master'`, one concurrency group for each tag, read permission at the top and `contents: write` only for the job. Print `RELEASE_AUTOMATION_TAG=$tag`. Stop at the start when the snapshot exists already. Use the pinned toolchain of `rust-toolchain.toml`.
  3. It measures the tag, the previous release and the anchor v0.11.0. The previous release is the highest release below the tag that is v0.7.0 or higher; for v0.7.0 it is `null`. When two of the versions are the same, it measures that version once. Put this rule in `scripts/benchmark-lib.mjs`, with tests for v0.7.0, v0.7.1, v0.11.0 and a later tag.
  4. It creates `sizes.json` again for all releases.
  5. In `release.yml`: the Linux build uploads the JavaScript and CSS bytes of `dist/` as the artifact `frontend-sizes.json`. `publish-release` downloads it and, after the Microsoft Store step, starts the workflow. The upload, the download and the start all have `continue-on-error: true`. When the artifact is missing, start the workflow without the two numbers.
  6. Add the check of the snapshot to P5 of `.agents/skills/runbooks/skills/release/ENTRY.md`: report slow results to the maintainer, but do not stop the release (D5).
  7. Commit: `feat(ci): record a performance snapshot for each release`.
- Validation: `bun run test:scripts` and `bun run check:rust-toolchain` pass. `actionlint` on both files, or a careful read when it is not installed. The complete proof is Task 4.6.
- Notes: The real start from `release.yml` can only be seen at the next release. Record this as an open check in the final report.

#### Task 4.3: `master` workflow

- Status: IN PROGRESS
- Depends On: 1.3, 3.2, 4.1
- Objective: Each push to `master` is compared with the latest release.
- Steps:
  1. Rebase `feat/benchmark-snapshots` on `origin/master`, because Task 1.3 changed the same workflow. Then rewrite `benchmark.yml`: publish the report page, build `master` and the latest release, run the pair script, publish to `master.json`.
  2. Remove the WebKit packages, `github-action-benchmark` and `ci_pipeline_duration`. Keep the path filter, and add `scripts/benchmark-*.mjs`.
  3. Alert for a metric of the "alert" group when its ratio is above 1.25 and it is not "noisy": comment on the commit and job warning. The job stays green (R3).
  4. A missing result fails the job (R6).
  5. Commit: `feat(ci): compare master with the latest release`.
- Validation: unit tests for the alert rule: above the limit, below it, noisy metric, "information only" metric. `bun run check:rust-toolchain` passes.
- Notes: The page is published before the measurement, so a failed measurement does not stop a page change.

#### Task 4.4: Report page

- Status: IN PROGRESS
- Depends On: 3.2, 4.1, 4.2, 4.3
- Objective: The page shows the long-term development first.
- Steps:
  1. New `benchmarks/index.html` with three tabs: **Releases** (anchor = 100, one chart for each metric, table with absolute values, installer and frontend sizes), **master** (ratio to the latest release), **Legacy** (the frozen `data.js` with release markers and a note about the noise).
  2. Mark noisy and "information only" values. Show the CPU for each snapshot, and a warning that the absolute times of different snapshots are not comparable.
  3. Keep one fixed limit: 150 ms for `search/all_match`.
  4. Keep the pinned Chart.js files with their integrity hashes. Use the name Fenmark.
  5. Show a clear message when a file is missing or damaged. Load the large `data.js` only when the Legacy tab opens.
  6. Commit: `feat(benchmarks): show releases on the report page`.
- Validation: open the page from a local server with example files: three tabs, light and dark mode, narrow window. Remove one release file, `sizes.json` and `master.json` in turn: the other parts still show. No script error in the browser console.
- Notes: The mapping of old releases to commits is in F2. Read the `dataviz` skill before you write the charts, if it is available.

#### Task 4.5: Remove the old benchmarks and update the documentation

- Status: IN PROGRESS
- Depends On: 4.2, 4.3, 4.4
- Objective: Only the new system stays in the repository.
- Steps:
  1. Delete `src-tauri/benches/`, its five `[[bench]]` entries, the Criterion dependency in `src-tauri/Cargo.toml:83`, and `[profile.bench]` in `Cargo.toml:17` (the release profile already has full LTO).
  2. Delete `src/lib/markdown.bench.ts`. Change the `bench` script in `package.json` to `vitest bench src --reporter=verbose`. Correct the file name in `scripts/check-test-runners.test.mjs:134`.
  3. Rewrite `benchmarks/CLAUDE.md`: metric list, "a new meaning needs a new name", how to add an adapter, how to change the anchor, how to start a snapshot by hand.
  4. Update the other references: root `CLAUDE.md` and `src-tauri/CLAUDE.md:8-11` (four crates), `src-tauri/CLAUDE.md:131-132`, `.github/dependabot.yml:28-29`, `.agents/skills/security-stance/SKILL.md:427`, `docs/best-practices/CI_BEST_PRACTICES.md:277`, and the comments in the manifests of both library crates. Leave `docs/OPEN_CORE_STRATEGY.md` unchanged.
  5. **Gate:** ask for the OK for this text in `PHILOSOPHY.md`. The principles do not change.
     - Line 238: "`cargo bench -p fenmark-bench` / `bun run bench`"
     - Line 242: "**Benchmark stack**: criterion 0.8 in `crates/fenmark-bench/` for the actions that a user waits for and for the AES-256-GCM cipher. CI compares each push to `master` with the latest release on the same runner, and alerts on a slowdown of more than 25% without blocking the build. Each release gets a permanent snapshot. Results are JSON files in `gh-pages`. See `benchmarks/CLAUDE.md` for the full guide."
  6. Update `CHANGELOG.md` ("Internal").
  7. Commit: `refactor(benchmarks): remove the old suite`.
- Validation: `git grep -nE "src-tauri/benches|(cipher|db|auth|backup|word_count)_bench|ci_pipeline_duration|markdown\.bench"` finds only history files (`CHANGELOG.md`, `docs/archive/`, `docs/explorations/`, `docs/plans/`, TODO archives), `docs/OPEN_CORE_STRATEGY.md`, the Legacy tab, and `PHILOSOPHY.md` if its text has no OK yet. `bun run test:scripts` passes. `cargo clippy --workspace --all-targets -- -D warnings` passes.
- Notes: Cipher and database benchmarks stay, so `PHILOSOPHY.md` principle 3 is kept.

#### Task 4.6: Merge and backfill

- Status: TO BE DONE
- Depends On: 1.3, 4.5
- Objective: The live page shows 13 releases.
- Steps:
  1. Run `bun run pre-commit`. **Gate:** ask for the OK to push and open the pull request. The maintainer merges.
  2. Check the first `master` run, and check that the live page is the new one.
  3. Start `benchmark-release.yml` for v0.11.0 first. Check its file, and check that `sizes.json` has all releases from v0.1.2.
  4. Then start v0.7.0 to v0.10.1, not more than 4 at the same time.
  5. Look at `search/no_match` for all releases. If the slowdown from F8 is confirmed, add a TODO with the `todo-manager` skill.
- Validation: `releases/index.json` lists 13 versions. v0.7.0 to v0.10.1 have 13 results each, v0.11.0 has 14. The live page shows them.
- Notes: Repeat a job when the CPU-bound metrics are "noisy". A snapshot that is already published needs the OK of the maintainer before it is removed and measured again.

### Milestone 5: Cleanup And Final Verification

- Status: TO BE DONE
- Purpose: Ensure the repository contains only intentional final artifacts and the complete change is verified.
- Exit Criteria: Intermediate artifacts are removed, the `## Pre-flight Checks` list passes, all final verification passes, and the plan status is COMPLETED.

#### Task 5.1: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 4.6
- Objective: Remove artifacts created only to support implementation.
- Steps:
  1. Remove the trial branch, the temporary workflow, the temporary `gh-pages` worktree and the extracted old releases, if they still exist.
  2. Delete the two scratch folders `fenmark-bench-harness` and `fenmark-bench-salvage`, but only after a check that the recovered data is on `gh-pages`.
  3. Check that `CHANGELOG.md` describes the final state.
- Validation: `git worktree list` and `git branch -a` show no temporary entry. The diff contains only intended files.
- Notes: Do not remove files of the maintainer or changes of other tasks.

#### Task 5.2: Final Verification

- Status: TO BE DONE
- Depends On: 5.1
- Objective: Validate the integrated change after cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Do the checks in `## Final Verification`.
  3. Fix failures and repeat, or record the blocker.
- Validation: All checks pass.
- Notes: Open check after the plan: the automatic start at the next release (Task 4.2).

## Project Gates

- Commit only in the steps that say "Commit". Push, pull request, `gh-pages` writes by hand and merges need the OK of the maintainer each time.
- Root `CLAUDE.md`: run the [post-task checklist](../best-practices/POST_TASK_BEST_PRACTICES.md) for each pull request.
- `CHANGELOG.md`: one "Internal" entry for each pull request.
- `PHILOSOPHY.md`: only with an explicit OK (Task 4.5).

## Pre-flight Checks

- [ ] `bun run pre-commit`
- [ ] `cargo test --workspace`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `bun run test:scripts`
- [ ] `cargo bench -p fenmark-bench -- --list` shows 14 names
- [ ] `bun run bench` runs only files in `src/`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies, when a validation
failure forces the plan to adapt, when an unplanned problem is found, or when a validation is
deliberately deferred. No entry is needed when execution matches the plan.

No entries yet. The first ID is DEC-001.

### DEC-001 — One commit for the crate

- Date: 2026-12-27
- Task: 2.1
- Decision: Tasks 2.1, 2.2 and 2.3 have one commit instead of three.
- Rationale: The parts were written and checked together; the adapter file touches all of them.

### DEC-002 — Fixtures outside the Criterion closure

- Date: 2026-12-27
- Task: 3.1
- Decision: The journals of export/json and journal/* moved out of the closure, and result checks moved into the measured function.
- Rationale: The first pair run took 17 minutes, because Criterion made these journals again for each sample.

### DEC-003 — Tasks 4.2 to 4.5 before the A/A test

- Date: 2026-12-27
- Task: 4.2
- Decision: The workflows, the page and the removal of the old suite are committed before Tasks 1.3 and 3.2 are finished. The branch is rebased after Task 1.3, and Task 3.2 can change the metric groups.
- Rationale: Tasks 1.3 and 3.2 wait for a push approval. Nothing of the later tasks depends on their result except the groups.

## Final Verification

1. The live page shows 13 releases, the `master` comparison and the Legacy tab, without console errors.
2. Two `master` runs in sequence both publish 14 results.
3. Remove one result in a test of the pair script: the script ends with an error code, writes no file, and nothing is published.
4. Each requirement R1 to R8 of the exploration has a proof in this plan.

## Review Disposition

Review by a second agent on 2026-12-27, before approval. Verdict: "Revise". Each finding was checked against the code.

| Finding | Result | Where |
| --- | --- | --- |
| H1 Frontend sizes are lost between jobs | Accepted, with an artifact | 4.2 |
| H2 Nothing publishes the new page | Accepted. A separate fast path for page changes is rejected: too much for little use | 4.1, 4.3, 4.6 |
| H3 No owner and no format for `sizes.json` | Accepted, simpler: made again for all releases in each run | "Data files", 4.1 |
| H4 No rule for the previous release of v0.7.0 and v0.11.0 | Accepted | 4.2 |
| H5 Crate can break old releases, and `test-support` can reach the app | Accepted. The fixture checks itself instead of a separate test, so the coverage gate stays unchanged | 2.1, 2.2 |
| H6 The run takes too long | Accepted. A prepared journal file only if the time check fails | 2.1, 2.2, 3.1, 3.2 |
| H7 Picture metrics do not measure the real work | Accepted | 2.2 |
| M1 to M3 Noise rule, A/A rule, list of names | Accepted. The A/A rule is 4 of 5 jobs | 3.1, 3.2 |
| M4 Order of tasks | Accepted, but 2.1 can still start early | 2.1, 4.3, 4.4 |
| M5, M6 Safe write to `gh-pages`, safe release workflow | Accepted | 1.1, 4.1, 4.2 |
| M7 Incomplete checks and references | Accepted, except "the `dataviz` skill does not exist": it exists in Claude Code | 1.2, 4.2 to 4.5 |
| L1 to L3 Details | Accepted | 1.1, 2.2, 3.2, 4.4, 4.5 |

## Approval Gate

Approved by the maintainer on 2026-12-27 ("implement the plan").

## Plan Self-Check

```
$ python3 scripts/check-plan.py <this-file>
W001 warning 0: Tracking says tracked but git does not track this file
0 error(s), 1 warning(s)
```

The warning is correct until the first commit of this plan. The repository tracks its plans.

Run: 2026-12-27

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
