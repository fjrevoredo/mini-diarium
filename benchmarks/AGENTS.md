# Benchmarks (benchmarks/) — Fenmark

The benchmarks answer two questions: how did the performance of Fenmark change from release to release, and did a change on `master` make an action slower? The measured actions are the ones that a user waits for, plus the AES-256-GCM cipher.

| Part | Where |
|---|---|
| Benchmarks | `crates/fenmark-bench/` (criterion). Uses only the core crate, never the app crate |
| Rules: metric list, groups, limits, anchor, adapters | `scripts/benchmark-lib.mjs` |
| Measurement of two or three versions | `scripts/benchmark-pair.mjs` |
| Writing to `gh-pages` | `scripts/benchmark-publish.mjs` |
| Report page | `benchmarks/index.html`, live at <https://fjrevoredo.github.io/mini-diarium/benchmarks/> |
| Workflows | `benchmark.yml` (push to `master`), `benchmark-release.yml` (one release) |

## Commands

| Command | What it does |
|---|---|
| `cargo bench -p fenmark-bench` | Run all benchmarks once |
| `cargo bench -p fenmark-bench -- --exact search/all_match` | Run one benchmark |
| `node scripts/benchmark-pair.mjs --subject new=HEAD --against latest --out result.json` | Compare a commit with the latest release |
| `bun run test:scripts` | Test the scripts |
| `bun run bench` | Vitest benchmarks of the frontend. Local only, never stored |

Do no other work on the machine while it measures.

## How a comparison works

The hosted runners use different processors, so a time from one run cannot be compared with a time from another run. Every comparison is therefore made in one job:

1. Each version is built from its own source, with its own `Cargo.lock`, toolchain, and shipped `[profile.release]` LTO setting (so older anchors such as `v0.11.0` keep full LTO while newer releases use thin LTO). The current `crates/fenmark-bench` is copied into it.
2. For each benchmark, the versions run in turns, three passes, with a different order in each pass.
3. The result is the median of the three ratios. A ratio above 1 means that the measured version is slower.
4. When the passes differ by more than 10%, the benchmark runs again. If they still differ, the result is marked as noisy.
5. A missing result is an error, and nothing is published.

A **release snapshot** compares the release with the release before it and with the anchor (`ANCHOR`, v0.11.0). The anchor makes all snapshots comparable: the page shows each release as a percentage of it. A **`master` run** compares the commit with the latest release.

A slowdown above 25% on `master` gives a comment on the commit and a warning in the job. It never fails the job (`PHILOSOPHY.md`, principle 3), and it is not given for a noisy result or for the group `information`.

## Files on `gh-pages` (`benchmarks/`)

| File | Content |
|---|---|
| `releases/vX.Y.Z.json` | Snapshot of one release. **Permanent: never overwrite or edit it** |
| `releases/index.json` | List of the snapshots |
| `master.json` | The newest 3,000 runs of `master`, about five years |
| `sizes.json` | Installer sizes of all releases, made again from the GitHub API with each snapshot |
| `data.js`, `legacy/` | Results of the old suite, until December 2026, frozen. Shown in the tab "Legacy" |

## Change the benchmarks

- **Never change what a name measures.** All releases are compared by name. Give a new meaning a new name.
- **Add a benchmark:** add it to `crates/fenmark-bench/benches/suite/main.rs`, to `METRICS` in `scripts/benchmark-lib.mjs`, and to `METRICS` in `index.html` (title and text). The pair script stops when the first two do not agree. Older releases have no value until their snapshot is measured again.
- **The core API changed:** put the difference in `benches/suite/adapter.rs` behind a new feature with the name of the oldest version that needs it (as `api-v0-10`), and add the version to `ADAPTERS`. Check it with a pair run against an old release.
- **A new anchor** makes the old snapshots impossible to compare with the new ones. Do not change it without a plan to measure all releases again.

## Add a snapshot by hand

```bash
gh workflow run benchmark-release.yml --ref master --field tag=vX.Y.Z
```

It works for v0.7.0 and later, and stops when the snapshot exists. Run at most four at the same time. To replace a bad snapshot, ask the maintainer first, then delete the file on `gh-pages` and start the workflow again. `release.yml` also gives the workflow the sizes of the built frontend; a snapshot by hand has none.

## Gotchas

1. **The dependency on the core crate is a dev-dependency.** A normal dependency with `test-support` would enable that feature for the app in `cargo build --workspace`.
2. **No `[lints] workspace = true` in the crate.** v0.7.0 to v0.7.4 have no `[workspace.lints]`, so the copy would not build there.
3. **Criterion calls the closure of `bench_function` many times.** Make shared journals outside of it, in a local `LazyCell`. A `static` never drops, so its temporary folder would stay on the disk.
4. **Criterion needs `--bench` when the program starts directly.** Without it, each benchmark runs one time as a test and writes no result.
5. **`search/all_match` is an architecture gate: 150 ms.** Above it, the design without a plaintext index must be reviewed.
6. **A faster `journal/unlock_password` can be a security problem.** It can mean weaker Argon2id parameters. A unit test in the crypto crate checks the parameters, not this benchmark.
7. **Equal pictures are stored only once.** The fixtures make each picture different and check the number of stored pictures.
8. **`backup/images` needs about 350 MiB** free in `FENMARK_BENCH_DIR`: two journals with 40 MB of pictures, and the 200 MiB that a backup keeps free. CI uses `/dev/shm`.
9. **Chart.js and `chartjs-plugin-annotation` belong together** (4 and 3). They load from a CDN with an integrity hash; change version and hash together.
