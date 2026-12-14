# Exploration Output: CI/CD and Local Pipeline Optimization Proposal

> Artifact type:
> [x] Proposal (a proposed set of architectural and configuration improvements, description only)
> [x] Decision Record (findings, empirical benchmarks, alternatives, review corrections, and trade-offs)
>
> This artifact contains no implementation code. It documents evidence, measurements, review corrections, trade-offs, and a phased rollout plan.

## Context

- **Why this exploration started**: CI workflows and release pipelines in Fenmark take too long (33.9m median / 35.2m 6-run average for `ci.yml`, 17.4m median and up to 50.2m for `release.yml`, 19.8m median for `msstore-publish.yml`, 12.3m median for `benchmark.yml`, and 13.3m median for `nix.yml`). The maintainer asked for a deeply researched, empirically tested proposal to cut pipeline times by at least 50%.
- **Date**: 2026-12-13 (revised after adversarial technical review by Claude Opus 5.5 high)
- **Worktree**: `D:\Repos\fenmark-pipeline-exploration` (branch `explore/pipeline-optimization`, based on `origin/master` commit `c2cf2c36`)
- **Sources consulted**:
  - All 10 workflow definitions under `.github/workflows/` (`ci.yml`, `release.yml`, `benchmark.yml`, `nix.yml`, `codeql.yml`, `flathub-publish.yml`, `msstore-publish.yml`, `homebrew-cask.yml`, `winget-publish.yml`, `indexnow.yml`) plus `.github/dependabot.yml`, `.github/codeql/codeql-config.yml`, `codecov.yml`, and `rust-toolchain.toml`
  - Repo policy and architecture docs: `docs/best-practices/CI_BEST_PRACTICES.md`, `benchmarks/CLAUDE.md`, `e2e/CLAUDE.md`, `src-tauri/CLAUDE.md`, `AGENTS.md`
  - Live GitHub Actions telemetry (last 20 runs per workflow, step-level timestamps from 6 recent `ci.yml` runs, raw logs for recent CI, Release, Benchmark, and Nix runs, GitHub Actions cache quota API, and branch ruleset `12872620`)
  - Last 100 commits on `master` for path-change frequency analysis
  - Build and test configurations: `Cargo.toml`, `src-tauri/Cargo.toml`, `Cargo.lock`, `src-tauri/tauri.conf.json`, `package.json`, `vitest.config.ts`, `wdio.conf.ts`, `nix/package.nix`, `flatpak/io.github.fjrevoredo.mini-diarium.yml`, `flatpak/generate-node-sources.mjs`, `e2e/specs/helpers.ts`, `src-tauri/benches/db_bench.rs`, and `scripts/{pre-commit.js,quick-check.js,verify-diagrams.mjs,release-preflight.mjs,build-msix.ps1}`
  - Local empirical A/B benchmarks executed on Windows 11 (16 logical CPUs, 31.9 GB RAM, `rustc 1.95.0`, `cargo-nextest 0.9.138`, `cargo-llvm-cov 0.9.0`, `bun 1.3.14`, `node v26.14.0`)

## Executive Summary

Cutting CI wall-clock time by over 50% requires combining two layers: speeding up the slowest jobs (backend tests, Windows setup, and Linux E2E hangs) and restructuring the serialized CI job graph. Neither layer weakens production security, Argon2id strength, or test coverage.

The five primary bottlenecks verified in logs and code are:

1. **Unoptimized debug Argon2id in backend tests** consumes 13m22s average (up to 17m32s, 3,510 CPU-seconds) inside `Test`, blocking all four build jobs. Optimizing the nine third-party crypto crates in `[profile.dev.package.<crate>]` reduced local `cargo llvm-cov nextest --workspace` execution by **89.6%** (`160.39s -> 16.71s`, 9.60x faster) with zero coverage diffs on the 1,045 unaffected tests.
2. **A 25-second D-Bus activation timeout and 5-second portal timeout per Linux E2E worker** waste roughly 4 to 5 minutes of dead wait inside `E2E Tests` (10m09s average across sequential `clean` and `stateful` runs). Because E2E sits at the end of the critical path, fixing this stall (after a targeted diagnostic run) and splitting `clean` and `stateful` into parallel jobs is mandatory to pass the 50% wall-clock target.
3. **Serialized CI job graph (`needs: [lint, test]`)** holds all four native builds behind `Test` and holds `E2E Tests` behind full `Build (Linux)` including 1m16s of AppImage bundling. Note that changing this DAG explicitly revises the current rule in `docs/best-practices/CI_BEST_PRACTICES.md:86` ("gate builds behind lint + test") and must update that doc in the same PR.
4. **Counterproductive Windows bun caching and 99.97% Actions cache quota exhaustion**: GitHub Actions cache sits at `10,734 / 10,737 MiB`, causing active evictions. Meanwhile, restoring 406 MB `~/.bun/install/cache` on `windows-latest` averages **3m26s** (peaking at **5m55s / 351s**) through Windows Defender, slower than uncached `bun install` in `release.yml` (**2m00s**).
5. **Cross-workflow duplication and waste**: `msstore-publish.yml` (19.8m median) rebuilds `mini-diarium.exe` cold with zero cache immediately after `release.yml` already built it; `benchmark.yml` (12.3m median) runs on every `master` push (even docs) and calls `create_database` (production Argon2id) inside `iter_batched` setup hundreds of times; `src-tauri/Cargo.toml:20` builds dead `staticlib` and `cdylib` mobile FFI targets (1.21 GB unused output).

### Realistic Projections (Phase-by-Phase and Per-Pipeline)

Phase 1 alone (quick wins without changing the CI DAG or E2E hang) cuts `ci.yml` from ~35m to **~21-22m (-38% to -40%)**. Crossing the 50% threshold requires Phase 2 (E2E hang fix + parallel DAG + PR path gating), which brings full-stack PRs to **~9.5-11.5m (-67% to -73%)** (conservatively allowing for unmeasured Windows/Linux warm CI variance) and docs-only PRs to **~0.7-1.0m (-97%)**.

| Pipeline | Current Baseline | Projected (After All Phases) | Reduction | Key Caveat / Measurement Status |
| --- | --- | --- | --- | --- |
| `ci.yml` (full-stack PR: FE + Rust + E2E) | 33.9m med / 35.2m 6-run avg (max 39.1m) | 9.5-11.5m (Phase 1 only: ~21-22m) | **67-73%** (Phase 1: -40%) | Depends on E2E diagnostic fix + per-OS `cache-targets` measurement |
| `ci.yml` (frontend-only PR) | 35.2m avg | 8.0-10.0m (builds + E2E dominate; fast tests run in parallel) | **72-77%** | Keeping both fast test jobs (`~45s` FE + `~2.5m` RS) adds 0s wall clock behind builds/E2E |
| `ci.yml` (docs / website-only PR) | 35.2m avg | 0.7-1.0m (PRs only; `master` stays full) | **97-98%** | Full CI must still run on `master` pushes (or preflight must verify last full green SHA) |
| `msstore-publish.yml` | 19.8m med (avg 16.7m, max 22.7m) | 4.8-5.5m | **72-76%** | Reuses `release.yml` Windows binary + sibling DLLs; requires MSIX smoke test |
| `release.yml` (tagged release) | 17.4m med (max 50.2m w/ macOS queue) | 10.0-12.5m (build time; queue excluded) | **30-45% med / >50% macOS job** | Linux release is 9m; splitting macOS adds a second runner queue risk |
| `benchmark.yml` (Rust push to `master`) | 12.3m med (max 16.9m) | 4.0-5.5m (skipped on ~80% of pushes) | **55-67%** (90%+ amortized) | Unmeasured on CI; fixing `db_bench` setup saves ~2m alone |
| `nix.yml` (lockfile / `nix/**` PRs only) | 13.3m med (recent 3 avg 10.8m) | 3.0-5.0m (warm `magic-nix-cache` + `crane`) | **62-77%** | Triggered only by `package-lock.json`, `nix/**`, `flake.*`; unmeasured |
| `codeql.yml` (non-Rust PR/push) | 7.6m med (10.0m runner-min) | 0.8-1.5m non-Rust; ~7m Rust | **80-89% non-Rust** | Weekly cron retains full 4-language scan |
| `flathub-publish.yml` | 1.9m med (1m56s) | 0.7-0.9m (40-55s) | **53-65%** | Concurrent `generate-node-sources.mjs` measured 6.7x faster locally |
| Local `bun run pre-commit` (warm) | ~315s (~5m15s) | ~75-95s (~1m25s) | **70-76%** | Avoid overlapping heavy Vitest + Rust builds if CPU contention flakes UI tests |

## Questions, Invariants, and Doc Conflicts

- **Branch ruleset (`12872620` on `master`)**: Does not hardcode required status check names. Splitting or renaming jobs will not block merges. Adding a final `ci-gate` job (`if: always()` checking every `needs.<job>.result`) provides a single stable check if branch protection adds required checks later.
- **Release preflight false-green hazard (`scripts/release-preflight.mjs:29`)**: Preflight queries `gh run list --workflow ci.yml --event push --commit <HEAD>` and accepts any green push run on `HEAD`. Because `ci.yml` sets `concurrency: cancel-in-progress: true`, path-filtering `push` runs on `master` creates a dangerous bypass: a docs-only push can cancel (or follow) a failed code push, pass its filtered subset, and leave a green `ci.yml` run on `HEAD` that lets a broken commit ship. **Required safeguard**: Run the full CI suite on `push` to `master` (apply path filtering to `pull_request` events only), OR update `release-preflight.mjs` to require an unfiltered full run on `HEAD` (or verify the tree against the last fully green SHA).
- **Undeclared conflicts with `docs/best-practices/CI_BEST_PRACTICES.md` and `benchmarks/CLAUDE.md`**:
  - `CI_BEST_PRACTICES.md:86` mandates gating builds behind lint + test and assumes a single `lint` job.
  - `CI_BEST_PRACTICES.md:144` and `ci.yml:389,465` mandate disabling caching for large release artifacts.
  - `benchmarks/CLAUDE.md` states `benchmark.yml` runs on every push to `master` and requires `jsdom` for DOMPurify testing.
  - Any implementation PR that changes these behaviors MUST update those documentation files in the same PR.
- **Codecov contract (`codecov.yml:3`)**: Sets `after_n_builds: 2` (`frontend` and `backend` flags). Splitting `Test` into `test-frontend` and `test-backend` preserves both uploads on full-stack PRs. Skipping one side on single-stack PRs requires replacing `after_n_builds: 2` with per-flag `carryforward: true`.
- **CRAP gate provenance (`ci.yml:264-363`, `docs/best-practices/CI_BEST_PRACTICES.md`)**: Whole-function CRAP comparison is blocking only on Linux CI using the same-run `src-tauri/lcov.info` produced by `cargo llvm-cov nextest --workspace`, and CRAP steps must remain after the Codecov upload. Local lcov verification ran on Windows only, so Phase 1 must verify the Linux CI CRAP delta artifact before declaring zero drift.
- **Security and privacy invariants**: No proposed optimization adds network access to the app, weakens production Argon2id (`m=65536, t=3, p=4`), or reduces production release optimization (`opt-level = 3`, `lto = true` in `release.yml`).

## Current Pipeline Baseline

### Workflow Telemetry (Last 20 Runs per Workflow)

Measured via GitHub Actions API on 2026-12-13 (`scratch/ci-summary.txt`). Note: the 6-run `ci.yml` detailed average (35m12s) comes from 6 runs on 2026-12-13 (four from PR #407); the 20-run median is 33m53s.

| Workflow | Trigger | Min | Median | Max | Notes |
| --- | --- | --- | --- | --- | --- |
| `ci.yml` | push + PR (`master`) | 28m19s | 33m53s | 39m09s | 6-run avg 35m12s wall, 71.0 runner-min across 7 jobs |
| `release.yml` | tag `v*.*.*` | 10m58s | 17m26s | 50m14s | 20-run max before v0.9.0 was 31m44s; v0.9.0 took 50m14s (26m51s macOS queue + 22m59s build) |
| `msstore-publish.yml` | workflow_dispatch | 14m21s | 19m48s | 22m44s | Rebuilds entire Windows release binary with zero caching |
| `nix.yml` | push + PR (filtered: `package-lock.json`, `nix/**`, `flake.*`, `nix.yml`) | 9m52s | 13m15s | 16m24s | Recent 3 runs avg 10m47s; does NOT run on regular app-code PRs |
| `benchmark.yml` | push (`master`, unfiltered) | 8m43s | 12m16s | 16m53s | Runs on every merge to `master`, including docs-only commits |
| `codeql.yml` | push + PR + weekly | 4m40s | 7m37s | 8m33s | 4 parallel jobs (`rust` = 7m16s avg; 10.0 runner-min total) |
| `flathub-publish.yml` | workflow_dispatch | 1m21s | 1m56s | 2m31s | 64% spent in sequential `generate-node-sources.mjs` |
| `winget-publish.yml` | workflow_dispatch | 46s | 53s | 1m13s | Already fast; no changes needed |
| `homebrew-cask.yml` | workflow_dispatch | 16s | 20s | 1m34s | Already fast; no changes needed |
| `indexnow.yml` | push (`website/**`) | 18s | 18s | 18s | Already fast; no changes needed |

### Current `ci.yml` Critical Path (6-Run Average)

```
0m       5m       10m      15m      20m      25m      30m      35m
|========|========|========|========|========|========|========|
[Lint 2.1m]
[================== Test 17.0m (Backend 13.4m + FE 1.5m) ==================]
                                     +-> [Build Linux 7.8m] -> [E2E 10.2m]   (End: 35.0m)
                                     +-> [Build Windows 14.3m (max 19.0m)]   (End: 31.3-36.0m)
                                     +-> [Build macOS 9.4m]                  (End: 26.4m)
                                     +-> [Flatpak x86_64 10.2m]              (End: 27.2m)
```

### Commit Change Profile (Last 100 Commits on `master`)

| Commit Category | Share of Last 100 Commits | Current `ci.yml` Work Done |
| --- | --- | --- |
| Docs, website, markdown, or `.agents/` only | ~35% | Runs full 35m CI + 7.6m CodeQL + 12.3m Benchmarks |
| No app code changed (docs, website, scripts, CI, configs) | ~53% | Runs full 35m CI + 7.6m CodeQL + 12.3m Benchmarks |
| Does not touch Rust (`src-tauri/`, `crates/`, `Cargo.*`) | ~79-83% | Runs 13.4m Rust tests, 3x Tauri builds, Flatpak, Rust CodeQL, Rust Benchmarks |
| Does not touch Frontend (`src/`, `package.json`, `bun.lock`) | ~78% | Runs Vitest, ESLint, Prettier, tsc, Playwright print tests |
| Touches Flatpak manifest, metadata, or lockfiles | ~13% | Flatpak runs on 100% of PRs and pushes anyway |

## Findings

### F1: Unoptimized Debug Argon2id Accounts for 99.6% of Backend Test Execution Time

- **Evidence**: In `ci.yml` run `49139094709` (`Test` job, 18m32s), compiling 3 crates under `cargo llvm-cov` took only 19s. Executing 1,049 tests via `cargo-nextest` took **14m40s** (879.9s wall, 3,510.0 CPU-seconds across 4 cores). Out of 1,049 tests, 459 tests took 1 second or longer and consumed **3,495.3s (99.6%)** of total CPU time. The slowest individual tests were `auth::replace_password::tests::test_key_file_replacement_policy_table` (53.5s), `auth::rotate::tests::test_after_upgrade_and_rotation_the_file_yields_no_key_without_the_password` (48.1s), and `commands::auth::auth_core::tests::test_all_methods_unlock_upgrades_the_password_slot_format` (38.9s).
- **Root cause**: Production Argon2id (`crates/mini-diarium-crypto/src/crypto/password.rs`) uses `m=65536 KiB, t=3, p=4`, which takes ~50-80ms optimized but 2-6 seconds in unoptimized debug builds (`opt-level = 0`), multiplied across hundreds of test fixtures.
- **Empirical test result**: Adding individual `[profile.dev.package.<name>]` entries with `opt-level = 3` in root `Cargo.toml` for the nine pure-crypto dependency crates (`argon2`, `blake2`, `aes`, `aes-gcm`, `ghash`, `polyval`, `sha2`, `curve25519-dalek`, `x25519-dalek`; note that literal `[profile.dev.package.*]` would optimize every dependency and is not what we want) leaves all three workspace crates at `opt-level = 0` for exact LLVM coverage instrumentation.
  - Baseline `cargo llvm-cov nextest --workspace`: **160.39s** test execution (`lcov`: 126 files, 26,035 lines, 24,091 hit = 92.5331%).
  - With the 9 per-crate overrides: **16.71s** test execution (**9.60x faster, -89.6%**). Example: `test_every_tampered_byte_fails` dropped from `19.15s` to `1.07s`; `test_create_and_unlock` dropped from `9.18s` to `0.53s`.
  - Coverage equivalence check (`scratch/compare-lcov.mjs`, run on Windows): across all 1,045 passing tests, **0 lines changed hit/miss status**; the only 9 differing lines in the lcov diff were inside the body of the single test that failed from the timestamp race below. Linux CI CRAP delta verification is still required when this ships.
- **Latent test bug discovered**: Running tests 9.6x faster exposed a race in `crates/mini-diarium-core/src/backup/relocate.rs:355-368` (`test_relocate_backups_merges_into_a_destination_that_already_has_snapshots`). `seed("merge-src")` and `seed("merge-dest")` previously ran >1 second apart solely because debug Argon2id was slow; at full speed both snapshots were generated within the same wall-clock second and collided on `backup-YYYY-MM-DD-HHhMMmSS.db`. Fixing that test (distinct filename or timestamp) is a prerequisite for this optimization.

### F2: Dead `staticlib` and `cdylib` Crate Types Emit 1.21 GB of Unused Artifacts and Extra Links

- **Evidence**: `src-tauri/Cargo.toml:20` declares `crate-type = ["staticlib", "cdylib", "rlib"]`. This boilerplate comes from the Tauri v2 mobile template (needed only for iOS/Android FFI), yet Fenmark targets desktop only (Windows, macOS, Linux).
- **Measured impact**:
  - In a local `cargo llvm-cov` build, Cargo generated an unused **1,093.17 MB** `mini_diarium_lib.lib`, a **116.14 MB** `mini_diarium_lib.pdb`, and a **2.40 MB** `mini_diarium_lib.dll` (**1.21 GB of dead output** per build).
  - Switching to `crate-type = ["rlib"]` reduced warm incremental `cargo llvm-cov` rebuild time from **40.44s to 28.12s (-30.5%)** and eliminated 1.21 GB of disk writes and cache bloat.
  - **Correction from review**: Verification with `cargo build --release -v` showed that Cargo passes `-C lto` only to the binary target (`mini-diarium`), not to the mixed-type library. Dropping `staticlib` and `cdylib` therefore removes duplicate dependency codegen, two unnecessary library links, and 1.21 GB of output rather than tripling full LTO passes. Release build time savings from this change alone need direct CI measurement.

### F3: Unused Assets in `public/` Bloat `dist/` and Shipped Installers; Global `build-override` Backfires

- **Evidence**: `public/` contains **1.83 MB** of files that the desktop app never loads at runtime: `public/demo.gif` (1,601 KB, referenced by `README.md:31`), `public/promotional/flatpak/*.png` (143 KB, referenced via commit-pinned URLs in `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml` and mentioned in `docs/FLATPAK_MAINTENANCE.md`), `public/logo-transparent.png` and `public/logo-transparent-wide.png` (84 KB), and template leftovers `public/tauri.svg` and `public/vite.svg`. Only `public/logo-transparent.svg` (0.4 KB) and `public/notifications.json` (21.2 KB) are referenced by `src/` or `index.html`. Vite copies all of `public/` into `dist/`, and `tauri::generate_context!()` compresses uncompressed assets with `brotli` quality 9 during release builds (skipping already-compressed formats on warm local builds when unchanged).
- **Empirical test result (Variant B vs Variant C)**:
  - **Variant B** (`rlib`, `LTO=false`, `opt-level=1`, `cgu=256`, current `dist/`, default `build-override=0`): Cold **280.20s**, Warm (1-file touch of `src-tauri/src/lib.rs`) **72.18s**.
  - **Variant C** (same flags + global `CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3` + unused assets removed from `dist/`): Cold **329.47s** (+49.3s slower), Warm (1-file touch) **54.67s** (-17.5s faster, -24.3%).
  - **Nuance and limits**: Because Variant C changed two variables together (removing dead `dist/` files AND setting `build-override=3`) and ran on a 16-thread local workstation, we cannot attribute the entire 17.5s warm gain to asset removal alone, nor can we extrapolate a 1-file 55s local rebuild directly to GitHub Actions (where `Swatinem/rust-cache` sets `cache-workspace-crates: false`, so all three workspace crates and asset embedding always recompile on CI).
  - **Actionable conclusion**: Do **not** set global `build-override.opt-level = 3` (it adds +49s on cold builds by optimizing every proc-macro). Do move unused marketing assets out of `public/` (updating `README.md:31` and `docs/FLATPAK_MAINTENANCE.md`; metainfo URLs are commit-pinned and stay valid) or point Vite `publicDir` at a clean `app-public/` folder. That cleanly shrinks every installer by ~1.7 MB with zero compile penalty.

### F4: Windows Bun Cache Is Actively Slower Than No Cache

- **Evidence**: Across 6 recent `ci.yml` runs, `Build (windows-latest)` averaged **14m15s** (max **18m55s**). The step breakdown (`scratch/ci-summary.txt`, `scratch/deep-dive.txt`) shows:
  - `Cache bun dependencies` (restoring 406 MB `~/.bun/install/cache` via `tar.exe`): **3m26s avg**, peaking at **5m55s (351s)** in run `49139094709`.
  - `Install frontend dependencies` (`bun install --frozen-lockfile` after restore): **52s avg** (41s in `49139094709`).
  - `Post Cache bun dependencies`: **35s avg** (up to **2m58s** on cache miss).
  - Total cached Windows JS setup: **4m53s avg** (up to **7m30s**).
  - Compare with `release.yml` on the exact same `windows-latest` runner without caching `~/.bun/install/cache`: `Install frontend dependencies` finishes in **2m00s avg** (`1m49s-2m10s`), saving **2m53s average** and **406 MB** per lockfile entry.
  - Even on Linux, `Cache bun dependencies` takes 22s + 3-9s post-save = 25-31s, whereas uncached `bun install --frozen-lockfile` in `E2E Tests` takes **4 seconds** (`min 2s, max 5s`).
- **Conclusion**: Removing the `~/.bun/install/cache` `actions/cache` step across all `ci.yml` jobs (Linux, macOS, Windows) is a pure net speedup and frees **2.31 GiB** of cache quota.

### F5: Serialized CI Job Graph Holds All Builds Behind Tests and E2E Behind AppImage Bundling

- **Evidence**: `.github/workflows/ci.yml:367,433,508` gate `build-linux`, `build-other`, and `flatpak` behind `needs: [lint, test]`. Inside `test`, Vitest, script tests, `llvm-cov nextest`, Playwright print tests, Codecov uploads, and CRAP run sequentially in one job. Inside `build-linux`, bundling `Fenmark_0.9.0_amd64.AppImage` takes **1m16s** (`17:39:53 -> 17:41:09` in `49139094709`) vs **1 second** for `.deb`, delaying the upload of `target/release/mini-diarium` to `e2e`.
- **Optimization (with required doc and correctness caveats)**:
  - Split `test` into parallel `test-frontend` (Vitest + script tests + Playwright print tests) and `test-backend` (`llvm-cov nextest` + Codecov + CRAP).
  - Allow `build-linux`, `build-other`, and `flatpak` to start in parallel with tests (after `changes` / fast lint) on PRs. Update `docs/best-practices/CI_BEST_PRACTICES.md:86` in the same PR to document why parallel PR builds with `cancel-in-progress: true` outperform serial gating.
  - On `pull_request` events, pass `--bundles deb` in `build-linux` (saving 1m16s before E2E) and skip MSI/NSIS bundling (`--no-bundle`) on Windows PR builds (saving ~25s); keep full AppImage, MSI, and NSIS bundling on `push` to `master` so installer regressions are still caught before release.
  - In `ci.yml`, test fast compile flags (`LTO=false`, `OPT_LEVEL=1`, `CODEGEN_UNITS=256`) together with per-crate release overrides for the 9 crypto crates so the E2E binary does not regress Argon2id speed during E2E auth steps.
  - Evaluate `cache-targets: true` on `build-linux` and `build-other` **per OS** (measuring Windows explicitly because restoring a large `target/` tarball on Windows can trigger the same Windows Defender penalty seen in F4). Update `CI_BEST_PRACTICES.md:144` and `ci.yml:389,465` for whichever OSes benefit.

### F6: Linux E2E Tests Stall for ~25s and ~5s on Almost Every Spec Worker Launch

- **Evidence**: Raw timestamped logs of `E2E Tests` (`ci-pr-49139094709__E2E_Tests.log`, `scratch/deep-dive.txt:58-133`) confirm repeated multi-second freezes across the 12 spec worker launches (6 `clean` + 6 `stateful`, taking 9m14s combined across the two steps, plus 55s setup = 10m09s total):
  - **~25s freeze**: 9 launches stall for ~25.0s, 1 for 24.3s, and 2 for 6.7s and 9.1s (~4m05s total). Critically, `dbind-WARNING **: AT-SPI: Error retrieving accessibility bus address: org.freedesktop.DBus.Error.ServiceUnknown` is an immediate error logged ~30ms after app start; the **25-second silence occurs AFTER it**. That 25s duration matches the default D-Bus method-call timeout, making a hung `xdg-desktop-portal` / `xdg-desktop-portal-gtk` activation (pulled in by `apt-get install` recommends in the E2E job) a stronger suspect than AT-SPI alone.
  - **~5s freeze**: In 11 of 12 launches, there is an exact **5.02-5.14s** gap between `E2E mode: forcing window to 800x660 before show` and `libEGL warning: DRI3 error` (~55s total). This matches `tao 0.38.0`'s `portal::theme()` hard-coded **5-second** portal timeout rather than a GPU DRI3 probe, so `LIBGL_ALWAYS_SOFTWARE=1` alone would not resolve it.
  - **Fixed 5s pause**: `e2e/specs/helpers.ts:31` calls `browser.pause(5000)` inside `connectToApp()` (this time is already included within the reported 3m24s Mocha spec durations, not additive on top of them).
- **Required diagnostic-first approach**:
  - Do **not** guess at environment variables blindly (`GTK_A11Y` is a GTK4 variable while Fenmark uses GTK3/WebKitGTK, and `dbus-run-session` can still activate `xdg-desktop-portal`).
  - Run one small diagnostic CI experiment first: capture `dbus-monitor` around app launch, test `apt-get install --no-install-recommends` (which also speeds up apt install and avoids pulling unnecessary portal packages), and isolate `NO_AT_BRIDGE=1` vs portal absence one variable at a time.
  - After identifying the exact D-Bus caller and eliminating the 25s + 5s stalls, replace `browser.pause(5000)` in `e2e/specs/helpers.ts:31` with DOM readiness polling (verified on both Linux WebKitGTK and Windows WebView2) and split `clean` and `stateful` into a 2-job parallel matrix. Realistic post-fix E2E wall clock is **~2m30s-3m00s** (setup ~45-55s + Mocha ~60-100s), down from 10m09s (**-70% to -75%**).
  - **Priority note**: Because E2E becomes the single longest job on the critical path right after F1, move this diagnostic + fix to the front of Phase 2 (ahead of DAG restructuring).

### F7: Missing Path-Aware Gating Wastes Over Half of PR CI, CodeQL, and Benchmark Runs

- **Evidence**: Neither `ci.yml`, `benchmark.yml`, nor `codeql.yml` filters jobs by changed paths. Across the last 100 commits on `master`, ~35% touched only docs/website/markdown and ~79-83% did not touch Rust, yet all of them triggered full CI, Rust CodeQL, and Rust Benchmarks.
- **Safe gating design (closing the false-green and filter-gap holes)**:
  - **`ci.yml`**:
    - Apply path filtering (`dorny/paths-filter`, pinned by SHA, with `pull-requests: read` permission) on **`pull_request` events only**. Run the **full suite on `push` to `master`** so a docs-only push can never cancel a failed code push and produce a false-green run for `scripts/release-preflight.mjs:29` (future refinement: skip repeating an identical tree on `master` only after `release-preflight.mjs` verifies a full green run).
    - **Complete filter lists**:
      - `rust` filter MUST include: `crates/**`, `src-tauri/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `ci/crap-baseline.json`, `.github/workflows/ci.yml`, plus the exact `docs/*.md` file embedded via `include_str!()` in `crates/mini-diarium-core/src/plugin/rhai_loader/mod.rs`.
      - `frontend` filter MUST include: `src/**`, `public/**`, `fonts/**`, `index.html`, `package.json`, `bun.lock`, `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `uno.config.ts`, `eslint.config.js`, `playwright.config.ts`, `.github/workflows/ci.yml`.
      - `e2e` filter MUST include: `e2e/**`, `wdio.conf.ts`, `scripts/run-e2e.js`, plus `rust` and `frontend`.
      - `scripts` filter (`scripts/**`) MUST run `test:scripts`, the CRAP normalizer/policy self-tests, and relevant guards (NOT treated as a <1m docs-only skip).
      - `flatpak` filter on PRs: `flatpak/**`, `data/linux/**`, `Cargo.lock`, `package-lock.json`, `fonts/**`, `.github/workflows/ci.yml` (always runs on `push` to `master`).
    - Add a final `ci-gate` job with `if: always()` that explicitly fails if any needed job has a result other than `success` or `skipped`.
  - **`benchmark.yml`**: Add `on.push.paths` covering `crates/**`, `src-tauri/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `benchmarks/**` (needed because the workflow publishes `benchmarks/index.html`), and `.github/workflows/benchmark.yml`, plus `workflow_dispatch`. Update `benchmarks/CLAUDE.md` in the same PR.
  - **`codeql.yml`**: Keep the weekly scheduled full 4-language scan, and gate PR/push matrix entries by changed paths (`actions` on `.github/**`, `javascript-typescript` on `src/**`, `scripts/**`, `website/**`, `e2e/**`, `flatpak/*.mjs`, `python` on `**/*.py`, `rust` on `crates/**`, `src-tauri/**`, `Cargo.*`, `rust-toolchain.toml`).

### F8: GitHub Actions Cache Quota Saturation (99.97%) Causes Evictions

- **Evidence**: Querying `GET /repos/fjrevoredo/mini-diarium/actions/cache/usage` on 2026-12-13 returned `10,734,224,472 / 10,737,418,240` bytes (**99.97% full**). Active eviction was directly observed in `ci-push-49133165697__Test.log` (`No cache found` for Rust and Playwright).
- **Verified cache breakdown (avoiding double-counting)**:
  - `*-bun-*` caches: **2.31 GiB** (remove completely).
  - Uncleaned PR branch caches (`refs/pull/*/merge`, all from PR #407 at snapshot time): **~4.5 GiB** (overlaps partly with bun/Playwright entries; total unique reclaimable across bun + PR + duplicate Playwright is **~5.6 GiB**, not 7 GiB).
  - **Stop PR cache growth at the source**: Set `save-if: ${{ github.ref == 'refs/heads/master' }}` on `Swatinem/rust-cache` across `ci.yml` so PRs read `master`'s warm cache without writing multi-hundred-MB per-PR caches. For any remaining closed-PR caches, use a scheduled workflow with `actions: write` running `gh cache delete` (not the legacy `gh actions-cache` extension, and not a `pull_request: [closed]` token which is read-only for fork/Dependabot PRs).
  - `playwright-chromium-1.65.1-<bun.lock hash>`: Each entry is **293 MB** (586 MB total for 2 copies). Changing the key (`ci.yml:192`) to `playwright-chromium-1.65.1-${{ runner.os }}` saves **~0.29 GiB** per extra lockfile hash and avoids redundant Chromium downloads on unrelated npm bumps.
  - Dead `d2-v0.7.1-linux` cache (`ci.yml:97-132`): **20 MB** and ~5s per job. `scripts/verify-diagrams.mjs:1-36` is pure Node SHA-256 hashing and never invokes `d2`. Remove those 35 lines cleanly.

### F9: Sequential `flatpak/generate-node-sources.mjs` Is Slow and Unreliable

- **Evidence**: `flatpak/generate-node-sources.mjs:70-90` sends a sequential HTTP `HEAD` request per npm package (476+ packages) with no retry logic. In CI it averages **59s** in `ci.yml` and **74s (64% of job time)** in `flathub-publish.yml`.
- **Empirical test result**:
  - Baseline `node flatpak/generate-node-sources.mjs` on this machine: ran for **80.57s** and **crashed with `Error: read ECONNRESET`**.
  - Concurrent prototype (`scratch/generate-node-sources-concurrent.mjs`, 32-way concurrency + 3-attempt exponential backoff retry; note modern Node already enables HTTP keep-alive by default): completed cleanly in **11.98s** (**6.7x faster, -85%**), writing `1,089,290` bytes.
  - **Verification requirement**: Because the sequential baseline crashed, byte-for-byte deterministic equivalence was not verified yet. Implementation must preserve deterministic package ordering and verify identical output against a successful sequential run.
  - **Flatpak CI build profile caveat**: Host `CARGO_PROFILE_*` environment variables do **not** pass into the `flatpak-builder` sandbox automatically. Speeding up CI Flatpak compilation (`5m45s`) requires passing build-option env overrides through a temporary CI-patched manifest copy (never touching the committed manifest or `flathub-publish.yml`).

### F10: `release.yml` Caching/macOS Serialization and `msstore-publish.yml` Redundant Full Build

- **Evidence (`release.yml`)**:
  - **Release cache miss is structural, not quota eviction**: `release.yml:122-135` writes `actions/cache` keys from tag refs (`refs/tags/v0.9.0`). GitHub Actions scopes caches by ref, so a cache saved on `refs/tags/v0.8.x` is never visible to `refs/tags/v0.9.0`, and nothing on `master` writes `*-cargo-release-*`. Switching to `Swatinem/rust-cache` with a tag-only `prefix-key: release` would have the exact same structural miss. Either remove the useless tag cache save (saving 12-30s per platform and quota) OR seed the release cache key from a `master` build job.
  - `Build Release (macos)` (`release.yml:100-163`) averages **18m57s** (22m59s on `v0.9.0`, plus a 26m51s runner queue wait) because `tauri build --target universal-apple-darwin` compiles `aarch64` (10m34s) and `x86_64` (9m31s) sequentially on one runner.
  - **macOS parallelization caveats**: Splitting into parallel `aarch64` and `x86_64` `--no-bundle` builds + a universal `lipo`/DMG assembly job can cut active macOS compile wall clock from ~19m to ~10m, BUT: (a) `lipo` invalidates the ad-hoc signature so the universal binary and `.app` bundle must be re-signed before DMG creation, (b) `publish-release` expects a single `Mini-Diarium-${VERSION}-macos.dmg`, (c) a dependent macOS combine job incurs a second macOS runner queue wait, and (d) `Build Release (linux)` already takes ~9-10m, so overall `release.yml` wall clock floors around **10-12m** unless Linux release builds are also accelerated.
- **Evidence (`msstore-publish.yml`)**:
  - `msstore-publish.yml:129-132` rebuilds `mini-diarium.exe` cold with zero caching (**9m31s-11m52s** + 1m52s `bun install`) minutes after `release.yml` already built it, while `scripts/build-msix.ps1` takes **5 seconds**.
  - **Correctness caveats when reusing the `release.yml` artifact**:
    - `tauri-action` in `release.yml` patches `target/release/mini-diarium.exe` in place with `msi` and then `nsis` bundle-type metadata, so the post-bundle exe is **not** bit-identical to `--no-bundle` (no app code currently reads the bundle-type marker, so it is likely harmless, or `release.yml` can copy the exe before bundling / test the resulting MSIX carefully).
    - `scripts/build-msix.ps1:140` also stages any `*.dll` files sitting directly beside `mini-diarium.exe`, so the artifact upload must include both `target/release/mini-diarium.exe` and any top-level `target/release/*.dll`.
    - Set artifact retention to at least **7 days** (not 1 day, which breaks later manual retries), grant `actions: read` to `msstore-publish.yml`, pass `--repo` and `GH_TOKEN` to `gh run download`, verify the source run's `headSha` matches the tag commit SHA, and retain the full build fallback when manually dispatched without a `release_run_id`.
  - Projects `msstore-publish.yml` from **19m48s median -> ~4m45s-5m30s (-72% to -76%)**.

### F11: `benchmark.yml` Compiles With Full LTO, Default `plotters`, and Calls Argon2id in `iter_batched` Setup

- **Evidence**: In run `49144934170` (11m06s), compiling 5 bench binaries took **4m42s** and running them took **5m07s** (`db_bench` alone took **2m42s**, 53% of runtime).
- **Three concrete fixes**:
  1. Add `[profile.bench] lto = "thin"` (or `lto = false`) so bench binaries do not inherit full LTO from `[profile.release]`, cutting the 4m42s compile phase while keeping `opt-level = 3`.
  2. **Corrected Criterion dependency fix**: In `criterion 0.8.2`, `html_reports` (`src-tauri/Cargo.toml:80`) is an empty no-op feature; the 3 `plotters*` crates in `Cargo.lock` come from Criterion's **default features**. Switching to `default-features = false, features = ["cargo_bench_support"]` (optionally keeping `rayon` if desired) removes those default plotting dependencies cleanly.
  3. `src-tauri/benches/db_bench.rs:60-71` (`bench_insert`) and `173-189` (`bench_delete`) call `create_database(":memory:", BENCH_PASSWORD)` (full production Argon2id) inside `iter_batched` setup hundreds of times. Replace setup with a cheaper auth initialization (for example `create_database_with_key_file` or a fast in-memory constructor) while **keeping per-batch fresh DB isolation** (do NOT reuse one growing DB for `bench_insert`, which would distort SQLite B-tree insert timings).

### F12: `nix.yml` Compiles 409 Derivations Cold and Has an Overly Broad `src` Filter

- **Evidence**: `nix.yml` is already path-filtered (`package-lock.json`, `nix/**`, `flake.nix`, `flake.lock`, `.github/workflows/nix.yml`), so it runs only on lockfile/Nix changes, not regular app-code PRs. When it does run, it takes **10m47s-13m15s** (`mini-diarium-0.9.0.drv` alone took **8m43s / 523s** in run `49144934114`) because `rustPlatform.buildRustPackage` builds all 383 Rust crates monolithically with no binary cache.
- **Additional issue**: `nix/package.nix:28-53` fails to exclude `website/`, `e2e/`, `benchmarks/`, `.github/`, `.agents/`, `flatpak/`, and `msix/`, so unrelated edits invalidate the Nix derivation hash when `nix build` is invoked.
- **Fix**: Tighten `nix/package.nix` `src` filter (explicitly keeping the `docs/*.md` file `include_str!()`'d by `rhai_loader/mod.rs`), add `DeterminateSystems/magic-nix-cache-action` in `nix.yml`, and evaluate migrating `nix/package.nix` from `buildRustPackage` to `crane` (`buildDepsOnly` + `buildPackage`). All Nix speedups remain projections until measured in a PR.

### F13: Frontend Tests (`happy-dom`), Toolchain Double-Sync, `npx tsx`, Dependabot, and Local Scripts

- **Vitest environment (`vitest.config.ts:13`)**: Switching from `jsdom` to already-installed `happy-dom` (`package.json:128`) cut local `bun run test:coverage` from **127.44s to 40.26s (3.17x faster, -68.4%)**, with 121/124 files passing unmodified. On CI, `Frontend tests` averages 1m27s, so the CI gain is ~50-60s (larger impact on local developer loops). **Constraint**: `benchmarks/CLAUDE.md` requires `jsdom` for DOMPurify sanitization tests; pin `src/lib/markdown.test.ts` (and any other DOMPurify test) to `// @vitest-environment jsdom` permanently rather than rewriting them for `happy-dom`.
- **Rust toolchain double-install (corrected)**: At the pinned SHA, `dtolnay/rust-toolchain` declares `toolchain` with `default: stable`, so omitting the input still installs `stable`. Fix by setting **`toolchain: "1.95"` explicitly** across workflows (plus a lint/check verifying it stays synced with `rust-toolchain.toml:2`) and explicitly listing `components: llvm-tools-preview` in the backend test job (since `rust-toolchain.toml:3` only lists `clippy, rustfmt`). Expected savings are modest on Linux (3-4s) and Windows CI (~7s), and 10-20s on macOS/release jobs.
- **Unpinned `npx tsx` in `package.json:45-46`**: Switching `validate:locales` and `sync-languages` to `bun scripts/...` eliminates `npx` cold startup/resolution overhead.
- **Ungrouped Dependabot `github-actions` (`.github/dependabot.yml:46-65`)**: Adding a `groups:` block collapses up to 5 separate weekly Actions PRs into 1 PR.
- **Local developer scripts (`scripts/quick-check.js`, `scripts/pre-commit.js`)**:
  - **Empirical test result**: Baseline `bun run check` took **51.48s** (mostly dominated by `npx tsx` startup inside `validate:locales`; the 8 individual checks summed to ~13.3s). Running all 8 checks concurrently via Node `Promise.all` with `bun scripts/validate-locales.ts` finished in **5.13s** (**10.0x total speedup, of which ~2.5x comes from parallelism and ~4x from removing `npx tsx`**).
  - For `scripts/pre-commit.js`, run the lightweight static guards in parallel and keep heavy Vitest and `cargo llvm-cov nextest` either sequential or capped in worker count to avoid CPU-contention timeouts in UI tests.

## Summary of Empirical Benchmarks (Measured Locally in Worktree)

Measured on Windows 11 (16 logical CPUs, commit `c2cf2c36`). Local absolute timings do not scale linearly to 4-core GitHub runners, so CI projections above apply conservative scaling.

| Benchmark | Baseline | Optimized Prototype | Measured Gain | Verification / Notes |
| --- | --- | --- | --- | --- |
| Rust `cargo llvm-cov nextest --workspace` (test execution) | 160.39s | 16.71s | **9.60x (-89.6%)** | 0 lcov diffs across 1,045 passing tests (Windows); exposed `relocate.rs:355` 1s timestamp race |
| Rust `cargo llvm-cov` warm incremental rebuild | 40.44s (`staticlib`+`cdylib`+`rlib`) | 28.12s (`rlib` only) | **1.44x (-30.5%)** | Eliminated 1,211.7 MB unused `.lib`/`.pdb`/`.dll` artifacts |
| Rust release build (`rlib`, `LTO=false`, `opt=1`, `cgu=256`): Variant B vs C | Cold 280.20s / Warm 72.18s | Cold 329.47s / Warm 54.67s | **Cold +17.6% worse / Warm -24.3%** | Proved global `build-override=3` backfires on cold builds; two variables changed in C |
| Frontend `bun run test:coverage` (124 files, 1,401 tests) | 127.44s wall (`jsdom`) | 40.26s wall (`happy-dom`) | **3.17x (-68.4%)** | 121/124 pass unmodified; pin DOMPurify tests to `jsdom` permanently |
| `flatpak/generate-node-sources.mjs` (476+ packages) | 80.57s + crashed (`ECONNRESET`) | 11.98s (32-way + retry) | **6.72x (-85.1%)** | Wrote `1,089,290`-byte JSON; must verify byte-identical ordered output vs passing baseline |
| Local `bun run check` (`scripts/quick-check.js`, 8 checks) | 51.48s (sequential + `npx tsx`) | 5.13s (parallel + `bun` locales) | **10.0x (-90.0%)** | ~4x from dropping `npx tsx`, ~2.5x from running 8 checks in parallel (`tsc` = 5.13s) |

## Projected `ci.yml` Critical Path (After Phase 1 + Phase 2)

```
0m       2m       4m       6m       8m       10m      12m
|========|========|========|========|========|========|
[changes 10s]
  +-> [lint-fe 30s] / [lint-rs 45s]
  +-> [test-fe 45s (happy-dom + print)]
  +-> [test-rs 2.5-3.0m (9 opt crypto crates + llvm-cov + CRAP)]
  +-> [build-linux 4.5-6.0m (deb only on PR)] -> [e2e-clean 2.8m]    (End: ~7.5-9.0m)
                                              -> [e2e-stateful 2.8m] (End: ~7.5-9.0m)
  +-> [build-macos 5.5-7.5m (rlib, fast CI profile)]                 (End: ~6.0-8.0m)
  +-> [build-windows 7.0-10.0m (no bun cache, --no-bundle on PR)]    (End: ~7.5-10.5m)
  +-> [flatpak 5-8m (only on lockfile/flatpak/master)]               (End: ~5.5-8.5m)
                                                            [ci-gate] (End: ~9.5-11.5m)
```

Compare with the current **33.9m median / 35.2m 6-run average**: full-stack PRs drop by **67-73%** even without assuming aggressive Windows `cache-targets: true` gains (and can drop further toward ~7-8m if per-OS `cache-targets: true` measures well on Windows and Linux).

## Options Compared

### Option 1: Speeding Up Backend Crypto Tests

| Option | How it works | Pros | Cons | Fit for context |
| --- | --- | --- | --- | --- |
| **A. Per-crate `[profile.dev.package.<name>] opt-level = 3` (Recommended)** | Optimize the 9 third-party crypto crates in dev/test builds while keeping all workspace crates at `opt-level = 0`. | 9.60x faster (`160.4s -> 16.7s`); zero production changes; exercises production Argon2id params; 0 lcov diffs on passing tests. | Adds ~10s once on cold cache; requires fixing `relocate.rs:355` race and confirming Linux CI CRAP delta. | Best fit. Zero security risk. |
| **B. Lower Argon2id params under `#[cfg(test)]`** | Reduce Argon2id memory/iterations in test builds. | Slightly faster (~5s). | Violates security-stance rule against test-only crypto divergences; breaks tests asserting Argon2id header params. | Rejected. |
| **C. Larger paid GitHub runners** | Throw more vCPUs at unoptimized debug Argon2id. | No Cargo changes. | Ongoing billing cost; does not help local developer tests; 53s single-test floor remains. | Rejected. |

### Option 2: Path Gating Safety vs `release-preflight.mjs`

| Option | How it works | Pros | Cons | Fit for context |
| --- | --- | --- | --- | --- |
| **A. Path-filter PRs only; run full CI on `push` to `master` (Recommended)** | `dorny/paths-filter` skips irrelevant jobs on `pull_request` (docs PRs finish in <1m); `push` to `master` always runs the full suite. | Eliminates the false-green bypass on `master` completely; zero changes needed to `release-preflight.mjs:29`; AppImage/MSI/NSIS/Flatpak still run on every merge. | Merge commits to `master` still run the full (~10m) suite even for docs-only merges. | Best fit. Simple, safe, zero release-preflight risk. |
| **B. Filter `master` pushes too + update `release-preflight.mjs`** | Filter `master` pushes and teach `release-preflight.mjs` to require an unfiltered full run on `HEAD` (or diff against last full green SHA). | Saves runner minutes on docs-only `master` pushes too. | More complex preflight logic and edge cases with squash merges and `cancel-in-progress: true`. | Viable future follow-up after Option A proves stable. |

### Option 3: Codecov `after_n_builds: 2` With Split Test Jobs

| Option | How it works | Pros | Cons | Fit for context |
| --- | --- | --- | --- | --- |
| **A. Keep `after_n_builds: 2` and run both fast test jobs on all app-code PRs (Recommended)** | Run `test-frontend` (~45s) and `test-backend` (~2.5m) in parallel on any PR that touches app code (frontend or Rust); skip both on docs/website-only PRs. | Adds **0s to wall-clock time** because both finish well before parallel builds + E2E (~8-10m); zero `codecov.yml` changes; no Codecov `carryforward` status flicker; preserves full cross-layer test signal. | Spends ~2.5 Ubuntu runner-minutes on frontend-only PRs (45s on Rust-only PRs). | Best fit once Phase 1 makes tests fast and Phase 2 runs builds in parallel. |
| **B. Drop `after_n_builds: 2` + enable `carryforward: true` per flag** | Skip `test-backend` on frontend-only PRs and skip `test-frontend` on Rust-only PRs, letting Codecov carry forward the unchanged flag. | Saves ~2.5 Ubuntu runner-minutes on single-stack PRs. | Saves **0s wall clock** (frontend PRs still run Linux/Windows/macOS builds + E2E for `dist/`); Codecov status posts and flips twice on full-stack PRs; higher config complexity. | Over-engineered for negligible runner-minute savings. |

### Option 4: `msstore-publish.yml` Binary Reuse

| Option | How it works | Pros | Cons | Fit for context |
| --- | --- | --- | --- | --- |
| **A. Download `mini-diarium.exe` (+ sibling `*.dll`) from `release.yml` (Recommended)** | `release.yml` uploads `mini-diarium.exe` and any top-level `target/release/*.dll` (7-day retention) and passes `release_run_id` to `msstore-publish.yml`. `msstore-publish.yml` verifies `headSha == tag commit`, downloads via `gh run download --repo`, packs MSIX (5s), and submits. Retains full-build fallback when `release_run_id` is absent. | Cuts `msstore-publish.yml` from 19.8m to ~5m (-75%); avoids rebuilding Windows cold. | Requires `actions: read` on `msstore-publish.yml`; post-bundle exe carries Tauri's `nsis` bundle marker (differs from `--no-bundle`, must smoke-test MSIX or copy exe before bundling). | Best fit. |
| **B. Pack unsigned MSIX inside `release.yml` `Build Release (windows)`** | Run `build-msix.ps1` in `release.yml` right after build and pass the `.msix` artifact. | Simplifies `msstore-publish.yml`. | Couples `release.yml` to `winappcli` installation. | Secondary alternative. |

## Risks and Unknowns

- **Linux E2E stall root cause must be confirmed empirically on Ubuntu 24.04**: The 25s freeze occurs *after* the immediate AT-SPI `ServiceUnknown` warning, and the 5s freeze matches `tao`'s `portal::theme()` timeout. Run a single diagnostic CI job with `dbus-monitor` and `--no-install-recommends` before finalizing the E2E fix.
- **CRAP baseline sensitivity on Linux**: Confirm on the Phase 1 PR that `cargo-crap` produces zero spurious deltas with the 9 per-crate dev crypto overrides under Linux `llvm-cov`.
- **Windows `cache-targets: true` Defender trade-off**: Restoring a multi-hundred-MB `target/` cache on `windows-latest` could trigger Windows Defender scanning overhead similar to F4. Benchmark `cache-targets: true` vs `false` separately per OS (Linux, macOS, Windows) and enable it only on OSes where wall-clock time actually drops.
- **`public/` asset references**: Verify all references (`README.md:31`, `docs/FLATPAK_MAINTENANCE.md`, and any `website/` copies) before moving `demo.gif` or `promotional/`. Metainfo URLs are commit-pinned and remain valid.
- **macOS release split queue risk**: Splitting macOS release into two parallel build jobs + a dependent combine/lipo/re-sign job adds a second macOS runner queue wait (v0.9.0 waited 26m51s once). Measure whether single-runner build gains from `rlib` + clean `public/` are already sufficient before introducing a dependent macOS job.

## Recommended Direction: Phased Rollout Plan

Execute in three incremental, independently measured PRs.

### Phase 1: Low-Risk High-Impact Wins (Cuts `ci.yml` from 35.2m to ~21-22m, -40%; Local Loop -75%)

1. **Optimize 9 crypto crates in `[profile.dev.package.<name>]` (`Cargo.toml`) and fix `relocate.rs:355` timestamp race**: Cuts `Backend tests` from 13m22s to ~1m30-2m00s on CI (verify Linux CRAP delta on this PR).
2. **Drop dead `staticlib` and `cdylib` (`src-tauri/Cargo.toml:20`)**: Eliminates 1.21 GB dead output, duplicate dep codegen, and two unnecessary links.
3. **Remove dead assets from `dist/` (Decided)**: Move unused files (`demo.gif`, `promotional/`, `logo-transparent*.png`, `tauri.svg`, `vite.svg`) from `public/` to `docs/archive/assets/` (updating `README.md:31` and `docs/FLATPAK_MAINTENANCE.md`), leaving only `logo-transparent.svg` and `notifications.json` in `public/`. Do not set global `build-override.opt-level = 3`.
4. **Fix cache quota crisis and Windows slowdown**:
   - Remove `~/.bun/install/cache` caching from `ci.yml` (-3-6m on Windows, frees 2.31 GiB).
   - Set `save-if: ${{ github.ref == 'refs/heads/master' }}` on `Swatinem/rust-cache` to stop PR cache bloat at the source.
   - Add a scheduled cleanup workflow (`actions: write`, `gh cache delete`) for stale closed-PR caches.
   - Remove dead `d2` cache/install steps from `ci.yml` (`scripts/verify-diagrams.mjs` never calls `d2`).
   - Remove `hashFiles('bun.lock')` from Playwright cache key (`ci.yml:192`, saves 293 MB per extra lockfile hash).
   - Pin `toolchain: "1.95"` explicitly in `dtolnay/rust-toolchain` steps (matching `rust-toolchain.toml`, keeping `components: llvm-tools-preview` on the test job) and add a parity check.
   - Switch `package.json` `validate:locales` / `sync-languages` from `npx tsx` to `bun`, and add `groups:` to `github-actions` in `.github/dependabot.yml`.
5. **Parallelize `flatpak/generate-node-sources.mjs`**: 32-way concurrency + 3-attempt retry + deterministic sorting, verified byte-identical against a successful baseline run.
6. **Switch Vitest to `happy-dom` (`vitest.config.ts`)**: Pin `src/lib/markdown.test.ts` (DOMPurify) to `// @vitest-environment jsdom` permanently per `benchmarks/CLAUDE.md`, and fix or annotate the other 2 failing test files.

### Phase 2: E2E Stall Diagnostic + Fix, CI DAG Restructure, and PR Path Gating (Cuts `ci.yml` to ~9.5-11.5m Full-Stack, <1m Docs, -67% to -97%)

1. **Diagnose and fix Linux E2E 25s + 5s freezes first**: Run one diagnostic CI pass (`dbus-monitor`, `apt-get install --no-install-recommends`, isolating `NO_AT_BRIDGE=1` and portal packages), apply the verified fix, replace `browser.pause(5000)` in `e2e/specs/helpers.ts:31` with DOM readiness polling, and split `clean` and `stateful` into a 2-job parallel matrix.
2. **Restructure `ci.yml` DAG (and update `docs/best-practices/CI_BEST_PRACTICES.md` in the same PR)**:
   - Add `changes` job (`dorny/paths-filter`, pinned by SHA, `pull-requests: read`) applied to `pull_request` events only; keep full CI on `push` to `master` so `release-preflight.mjs` can never accept a false green.
   - Split `lint` and `test` into parallel frontend/Rust jobs while keeping `codecov.yml` `after_n_builds: 2` intact (both fast test jobs run on any app-code PR and skip together on docs/website-only PRs).
   - Start `build-linux`, `build-other`, and `flatpak` in parallel with tests; use `--bundles deb` on Linux PRs and `--no-bundle` on Windows PRs (keep full bundles on `master` push); add release crypto crate overrides if `OPT_LEVEL=1` is used for the E2E binary; benchmark `cache-targets: true` per OS before enabling on Windows.
   - Add a final `ci-gate` job (`if: always()`) checking every `needs.*.result`.
3. **Add path filters to `benchmark.yml` and `codeql.yml`**: Include `benchmarks/**` and `rust-toolchain.toml` in `benchmark.yml` (updating `benchmarks/CLAUDE.md`); gate `codeql.yml` per language on PR/push while keeping full weekly cron scans.
4. **Parallelize local `scripts/quick-check.js` and fast guards in `scripts/pre-commit.js`**.

### Phase 3: Release, Store, Benchmarks, and Nix Acceleration (55-77% Cuts Across Secondary Pipelines)

1. **`msstore-publish.yml` + `release.yml` artifact reuse**: Upload `mini-diarium.exe` (+ any sibling `*.dll`, ideally copied before MSI/NSIS patching or smoke-tested post-patch) with 7-day retention from `release.yml`; pass `release_run_id` to `msstore-publish.yml`, verify `headSha == tag commit`, download via `gh run download`, and keep full-build fallback for manual dry runs.
2. **`release.yml` cache and macOS cleanup**: Remove the structurally unshared tag-only cargo cache (or seed it from `master`). Measure post-Phase-1 macOS build time before deciding whether parallel `aarch64` + `x86_64` + `lipo`/re-sign beats the extra macOS queue wait.
3. **`benchmark.yml` and `src-tauri/benches/db_bench.rs`**: Set `[profile.bench] lto = "thin"`, switch `criterion` in `src-tauri/Cargo.toml:80` to `default-features = false, features = ["cargo_bench_support"]`, and replace Argon2id `create_database` inside `db_bench` `iter_batched` setup with a fast per-batch isolated DB setup.
4. **`nix.yml` and `nix/package.nix`**: Tighten `src` filter in `nix/package.nix` (keeping the `include_str!` doc file), add `DeterminateSystems/magic-nix-cache-action`, and benchmark `crane` (`buildDepsOnly`) in a dedicated PR.

## Next Steps

- [x] Decision 1 (`public/` unused assets): move to `docs/archive/assets/`.
- [ ] Confirm Decision 2 (recommended: keep `codecov.yml` `after_n_builds: 2` and run both fast test jobs on all app-code PRs).
- [ ] Exit exploration mode and implement Phase 1 first, verifying the Linux CI CRAP delta and real Phase 1 wall-clock reduction (~35m -> ~21-22m).
- [ ] Run the one-step E2E `dbus-monitor` diagnostic on CI at the start of Phase 2 before locking in the E2E fix and DAG restructure.
