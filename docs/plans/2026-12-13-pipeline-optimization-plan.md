# pipeline-optimization

## Metadata

- Plan Status: IN PROGRESS
- Plan Format: manual-planning v2.1.0
- Template: milestoned
- Tracking: tracked (this repository commits active plans under `docs/plans/`)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-14 00:16 UTC
- State: Milestone 1 is complete. All Phase 2 code is committed locally on explore/pipeline-optimization-phase-2 and is not pushed. Task 2.6 step 3 waits for the maintainer's confirmation to push and open the PR. Then confirm the live criteria of Tasks 2.2, 2.3, 2.4 and 2.7 (DEC-013).
- Green / Red: Green: pre-commit, test:scripts 134/134, local E2E 6/6 three times, actionlint (2026-12-14). Not run: Phase 2 on live CI
- Next runnable: 2.6
- Live environment: Worktree D:/Repos/fenmark-pipeline-exploration; heavy commands use the lock folder D:/Repos/mini-diarium/.git/heavy-work.lock
- Next IDs: Task 2.8; DEC-014
- Risks: First PR run has cold Rust caches because the job names changed; open PRs #421-#424 can conflict in ci.yml; CodeQL can report missing configurations when a PR skips a language
- Stop: gate — push the branch and open the Phase 2 PR

## Context For A Clean Session

- Repository: `D:\Repos\fenmark-pipeline-exploration` (git worktree of `D:\Repos\mini-diarium`), branch `explore/pipeline-optimization`, based on `origin/master` commit `c2cf2c36`.
- Originating exploration: `docs/explorations/2026-12-13-pipeline-optimization-proposal.md` (audited by Claude Opus 5.5 high; this plan also audited by Claude Opus 5.5 high with all 11 critical defects fixed).
- Stack and versions: Rust `1.95` (`rust-toolchain.toml:2-3`), virtual Cargo workspace (`Cargo.toml:1-4`: `src-tauri`, `crates/mini-diarium-core`, `crates/mini-diarium-crypto`), Node `24.23.0` (`ci.yml:25`), Bun `1.2` (`ci.yml:29`), SolidJS `2.0.4`, Vite `8.4.0`, Vitest `5.1.2` (`jsdom` + `happy-dom` in `package.json:128-129`), Playwright `1.65.0`, WebdriverIO `10.2.0`, Tauri `2.13.0` (`src-tauri/Cargo.toml:36`), Flatpak GNOME 50 (`flatpak/io.github.fjrevoredo.mini-diarium.yml:2-3`), Nix (`nix/package.nix`), MSIX (`scripts/build-msix.ps1`).
- Shell note (`AGENTS.md § Execution Environment`): run `cmd.exe /c bun ...` from WSL or bare `bun` / `cargo` from Windows PowerShell 5.1 (never `&&` in PowerShell 5.1).
- Exact commands:
  - Test (frontend): `bun run test:coverage` and `bun run test:print`
  - Test (scripts): `bun run test:scripts`
  - Test (backend, all 3 crates): `cargo test --workspace` and (from `src-tauri/`) `cargo llvm-cov nextest --workspace --no-fail-fast --lcov --output-path lcov.info`
  - Test (E2E local Windows): `bun run test:e2e:local`
  - Lint: `bun run lint`, `bun run format:check`, `bun run type-check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`
  - Full local gate: `bun run pre-commit` and `bun run coverage:diff`
  - Build: `bun run build` and `cargo build --release --manifest-path src-tauri/Cargo.toml`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| `ci.yml` baseline | 33.9m med / 35.2m 6-run avg (max 39.1m), 71.0 runner-m | GitHub Actions API (last 20 runs, 2026-12-13) |
| Backend test hotspot | 13m22s avg CI (879.9s wall / 3,510 CPU-s in run `49139094709`), 99.6% in 459 Argon2id tests | Parsed `ci-pr-49139094709__Test.log` |
| Dead library outputs | `src-tauri/Cargo.toml:20` builds `staticlib`+`cdylib`+`rlib` (1,211.7 MB unused `.lib`/`.pdb`/`.dll`) | Local `cargo llvm-cov` target inspection |
| Dead `public/` assets | 1.83 MB unused at runtime (`demo.gif`, `promotional/`, `logo-transparent*.png`, `tauri.svg`, `vite.svg`) | Repo grep + `public/` inspection |
| `docs/archive/assets/` | Already exists in repository | `Get-ChildItem docs/archive` |
| Actions cache quota | `10,734,224,472 / 10,737,418,240` bytes (99.97% full); Windows bun restore avg 3m26s (max 5m55s) | `gh api repos/fjrevoredo/mini-diarium/actions/cache/usage` |
| `d2` in `ci.yml:97-132` | Dead 20 MB cache + install; `scripts/verify-diagrams.mjs:1-36` only hashes files in Node | Read `scripts/verify-diagrams.mjs:1-36` |
| Rust `include_str!` docs | `docs/user-plugins/USER_PLUGIN_GUIDE.md` (`rhai_loader/mod.rs:23`) and `docs/user-plugins/plain-text-timeline.rhai` (`rhai_loader/test_support.rs:7`) | `Select-String include_str!` across `crates/` and `src-tauri/` |
| Frontend test external file | `Wordmark.test.tsx:35` reads a file from `docs/brand/` | Opus 5.5 plan review verification |
| `dtolnay/rust-toolchain` | 8 occurrences across 4 workflows pass `toolchain: stable` while `rust-toolchain.toml:2` pins `1.95`; pinned action defaults `toolchain` to `stable` | `Select-String dtolnay/rust-toolchain .github/workflows/*.yml` |
| Branch ruleset `12872620` | No hardcoded required status check names on `master` | `gh api repos/fjrevoredo/mini-diarium/rulesets/12872620` |
| `nix.yml` triggers | Already path-filtered to `package-lock.json`, `nix/**`, `flake.nix`, `flake.lock`, `.github/workflows/nix.yml` | Read `.github/workflows/nix.yml:9-22` |
| `codecov.yml:3` | `after_n_builds: 2` (`frontend` and `backend` flags) | Read `codecov.yml:1-22` |
| `release-preflight.mjs:29` | Requires a green `push` run of `ci.yml` on `HEAD` before tagging | Read `scripts/release-preflight.mjs:29` |
| `pre-commit.js` text test | `scripts/crap-advisory.test.mjs:138-149` inspects `scripts/pre-commit.js` markers `// 7b.`, `// 8.`, `freshBackendCoverage`, `results.warnings.push` | Opus 5.5 plan review verification |
| Fast DB bench constructor | `mini_diarium_lib::db::create_database_auto(":memory:", &[7u8; 32])` is public, creates full schema, uses no Argon2id | Opus 5.5 plan review verification |
| App first-paint overlay | `index.html` hides `#root` (`opacity: 0`) under `#app-loading` (`z-index: 9999`) until `src/index.tsx` adds `#root.loaded` and removes `#app-loading` | Opus 5.5 plan review verification |

### Hard constraints

- **Never weaken production crypto or add `#[cfg(test)]` Argon2id shortcuts** — violates `PHILOSOPHY.md` (`password.rs` keeps `m=65536, t=3, p=4`); use per-crate `[profile.dev.package.<name>] opt-level = 3` only.
- **Never path-filter `push` runs on `master` in `ci.yml` or `codeql.yml`** — with `cancel-in-progress: true`, a docs push can cancel a code run and create a false-green `ci.yml` bypassing `scripts/release-preflight.mjs:29` or leave `master` unscanned. Filter `pull_request` only.
- **Never let frontend PRs skip `scripts/check-no-network.ps1`** — it scans `src/**/*.ts(x)` too, so keep it in always-run `lint-frontend` (`PHILOSOPHY.md`).
- **Keep `codecov.yml:3` (`after_n_builds: 2`) and Linux CRAP provenance (`ci.yml:264-363`) intact** — run both `test-frontend` and `test-backend` on every app-code PR, skip both on docs-only PRs, keep `actions/setup-node` on `test-backend`, keep CRAP after Codecov.
- **Pin every third-party or new GitHub Action by 40-char commit SHA and avoid `curl -L`** — required by `CI_BEST_PRACTICES.md` (`S6506`, `S8543`).
- **Keep DOMPurify tests/benchmarks on `jsdom`** — required by `benchmarks/CLAUDE.md:81`.
- **Update conflicting docs in the same PR** — `CI_BEST_PRACTICES.md:86,144`, `benchmarks/CLAUDE.md:17,56,81`, and `docs/releasing/RELEASING.md`.
- **Preserve `[profile.release]` (`Cargo.toml:12-14`) and `master` E2E fidelity** — apply fast CI flags (`LTO=false`, `OPT_LEVEL=1`, `CGU=256` + CI `.cargo/config.toml` crypto overrides) to `pull_request` builds only.
- **Respect approval boundaries** — plan approval authorizes local task commits; pushes, PRs, merges, and `release.yml`/`msstore-publish.yml` dispatches (note `release.yml:213-283` submits real SignPath requests) require explicit user confirmation.

## Goal

Cut `ci.yml` full-stack PR wall-clock time by >65% (from 35.2m avg / 33.9m med to ~9.5-11.5m), docs/website PR time by >95% (~0.8m), local `bun run pre-commit` by ~75% (~5m15s to ~1m20s), and secondary pipelines (`msstore-publish.yml`, `benchmark.yml`, `nix.yml`, `codeql.yml` non-Rust PRs, `flathub-publish.yml`) by 55-77% across three incrementally measured milestones without reducing security, coverage, or release quality.

## Scope

- Rust profiles/crate types (`Cargo.toml`, `src-tauri/Cargo.toml`, `Cargo.lock`) and `crates/mini-diarium-core/src/backup/relocate.rs:355-368`.
- Moving unused `public/` assets to `docs/archive/assets/` (`README.md:31`, `docs/FLATPAK_MAINTENANCE.md:225,250`, `scripts/generate-website-assets.cmd:33`).
- `.github/workflows/{ci,release,msstore-publish,benchmark,nix,codeql,flathub-publish,cache-cleanup}.yml` and `.github/dependabot.yml`.
- Tooling & tests: `flatpak/generate-node-sources.mjs`, `scripts/{generate-node-sources.test.mjs,check-rust-toolchain-sync.mjs,check-rust-toolchain-sync.test.mjs,quick-check.js,pre-commit.js,validate-locales.ts,sync-languages.ts}`, `vitest.config.ts`, `src/lib/markdown.{test,bench}.ts`, `PreferencesDataTab.test.tsx`, `BackupsPanel.test.tsx`, `e2e/specs/helpers.ts`, `src-tauri/benches/db_bench.rs`, `nix/package.nix`, `package.json`, `.agents/skills/runbooks/skills/add-locale/ENTRY.md:97,111`.
- Docs sync: `docs/best-practices/CI_BEST_PRACTICES.md`, `benchmarks/CLAUDE.md`, `e2e/CLAUDE.md`, `docs/releasing/RELEASING.md`, `CHANGELOG.md`.

## Non-Goals

- Weakening production Argon2id parameters or adding `#[cfg(test)]` crypto shortcuts.
- Paid GitHub larger runners or self-hosted runners.
- Changing `winget-publish.yml` (53s), `homebrew-cask.yml` (20s), or `indexnow.yml` (18s).
- Changing `codecov.yml` (`after_n_builds: 2` stays intact; both fast test jobs run on all app-code PRs).
- Setting global `CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3` (empirically measured +49.3s cold regression: `280.2s -> 329.5s`).

## Assumptions

- Local benchmarks ran on Windows 11 (`rustc 1.95.0`, `bun 1.3.14`, 16 threads); CI speedups on 4-core GitHub runners are verified via live PR + post-merge `master` runs at the end of each milestone (`Task 1.7`, `Task 2.6`, `Task 3.5`).
- `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml:45,49,53` pins promotional screenshot URLs to commit SHA `76c8c76d4ba35569f372b4d070df3c9b293761ce`, so moving `public/promotional/flatpak/*.png` on `master` does not break existing Flathub AppStream URLs.
- Existing `scripts/check-test-runners.mjs` requires every `*.test.*` file to belong to a gated runner (`package.json:59`).

## Open Questions

- Q1 (2026-12-13): Move unused `public/` assets (`demo.gif`, `promotional/`, `logo-transparent*.png`, `tauri.svg`, `vite.svg`) out of `public/` or rename Vite `publicDir`?
  - Resolved: Move them into `docs/archive/assets/` (updating `README.md:31`, `docs/FLATPAK_MAINTENANCE.md:225,250`, and `scripts/generate-website-assets.cmd:33`).
- Q2 (2026-12-13): Drop `codecov.yml:3` `after_n_builds: 2` for `carryforward: true` or keep both fast test jobs on all app-code PRs?
  - Resolved: Keep `codecov.yml:3` (`after_n_builds: 2`) untouched and run both fast test jobs (`test-frontend` ~45s + `test-backend` ~2.5m) in parallel on every app-code PR; skip both together on docs/website-only PRs.

## Milestones

### Milestone 1: Phase 1 — Low-Risk High-Impact Wins

- Status: COMPLETED
- Purpose: Eliminate zero-architecture-risk wastes (debug Argon2id tests, dead `staticlib`/`cdylib`, dead `public/` assets, Windows bun cache, 99.97% cache quota, sequential `generate-node-sources.mjs`, `jsdom` Vitest overhead, `npx tsx`, double Rust toolchain sync, ungrouped Dependabot) in one PR merged to `master`.
- Exit Criteria: Phase 1 PR is merged to `master`, warm post-merge `ci.yml` on `master` passes with Linux CRAP gate clean, `ci.yml` warm wall clock drops from ~35.2m to ~21-22m (-38% to -40%), `flathub-publish.yml` / Flatpak `generate-node-sources.mjs` drops from 59-74s to <=20s, `cache-cleanup.yml` runs on `master` bringing Actions cache usage below 50% of the 10 GiB limit, and local `bun run pre-commit` passes cleanly.

#### Task 1.1: Optimize 9 Dev Crypto Crates and Fix Backup Relocate Timestamp Race

- Status: COMPLETED
- Depends On: none
- Objective: Cut `cargo llvm-cov nextest --workspace` test execution by ~9x (`160s -> ~17s` locally, `13m22s -> ~1m45s` on CI) without weakening crypto parameters or altering workspace line coverage.
- Steps:
  1. In root `Cargo.toml:12-14`, append explicit `[profile.dev.package.<name>]` blocks with `opt-level = 3` for the 9 third-party crypto crates only: `argon2`, `blake2`, `aes`, `aes-gcm`, `ghash`, `polyval`, `sha2`, `curve25519-dalek`, and `x25519-dalek` (do NOT use wildcard `[profile.dev.package.*]`).
  2. Inspect `crates/mini-diarium-core/src/backup/relocate.rs:355-368` (`test_relocate_backups_merges_into_a_destination_that_already_has_snapshots`) where `seed("merge-src")` and `seed("merge-dest")` collide on `backup-YYYY-MM-DD-HHhMMmSS.db` when both execute within the same wall-clock second.
  3. Reproduce the failure first under the new `Cargo.toml` profile (`cargo nextest run --manifest-path crates/mini-diarium-core/Cargo.toml test_relocate_backups_merges_into_a_destination_that_already_has_snapshots --retries 0`), then update the test setup so the two seeded snapshots always have distinct timestamp filenames AND matching backup manifest entries (updating the snapshot filename in both disk file and manifest JSON/metadata if present, without sleeping or changing production code).
  4. From `src-tauri/`, run `cargo llvm-cov nextest --workspace --no-fail-fast --lcov --output-path lcov.info` and verify all 1,046+ tests pass and `test_relocate_backups_merges_into_a_destination_that_already_has_snapshots` passes 10 consecutive runs (`1..10 | ForEach-Object { cargo nextest run --manifest-path crates/mini-diarium-core/Cargo.toml test_relocate_backups_merges_into_a_destination_that_already_has_snapshots --retries 0; if ($LASTEXITCODE -ne 0) { exit 1 } }`).
  5. Commit: `perf(rust): optimize dev crypto dependencies and fix backup relocate test timestamp race`.
- Validation: `cargo llvm-cov nextest --workspace --no-fail-fast --lcov --output-path lcov.info` (run from `src-tauri/`) passes with 0 failures in under 30s execution time locally, and the 10-iteration nextest loop exits 0.
- Notes: Workspace crates (`mini-diarium`, `mini-diarium-core`, `mini-diarium-crypto`) stay at `opt-level = 0`. Linux CRAP delta confirmation happens in Task 1.7.

#### Task 1.2: Remove Dead Mobile FFI Crate Types (`staticlib` and `cdylib`)

- Status: COMPLETED
- Depends On: none
- Objective: Stop Cargo from emitting 1.21 GB of unused `.lib`/`.pdb`/`.dll` artifacts and running two extra library links on every desktop build and test run.
- Steps:
  1. In `src-tauri/Cargo.toml:20`, change `crate-type = ["staticlib", "cdylib", "rlib"]` to `crate-type = ["rlib"]` with a concise comment noting desktop-only targets (keep `name = "mini_diarium_lib"` at `src-tauri/Cargo.toml:19` so `src-tauri/benches/*.rs` imports continue resolving).
  2. Delete any pre-existing `target/**/mini_diarium_lib.{dll,lib,pdb}` files before rebuilding so stale outputs do not mask verification.
  3. Run `cargo check --workspace --all-targets`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings`.
  4. Commit: `perf(rust): drop unused staticlib and cdylib crate types`.
- Validation: `cargo check --workspace --all-targets` and `cargo clippy --workspace --all-targets -- -D warnings` exit 0, and `Get-ChildItem -Recurse target -Include mini_diarium_lib.dll,mini_diarium_lib.lib` produces empty output (remember empty output is the passing condition).
- Notes: Affects `src-tauri/Cargo.toml:20` only.

#### Task 1.3: Archive Unused `public/` Assets Out of Vite `dist/`

- Status: COMPLETED
- Depends On: none
- Objective: Remove 1.83 MB of marketing and template assets from `public/` so Vite no longer copies them into `dist/` and Tauri no longer embeds/compresses them into every binary and installer.
- Steps:
  1. Move `public/demo.gif`, `public/promotional/`, `public/logo-transparent.png`, `public/logo-transparent-wide.png`, `public/tauri.svg`, and `public/vite.svg` into `docs/archive/assets/` using `git mv` (leaving only `public/logo-transparent.svg` and `public/notifications.json`).
  2. Update `README.md:31` (`<img src="docs/archive/assets/demo.gif" ... />`), `docs/FLATPAK_MAINTENANCE.md:225,250` (update path to `docs/archive/assets/promotional/flatpak/` and note that the next screenshot re-pin must also update the URL path in `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml`), and `scripts/generate-website-assets.cmd:33` (`docs/archive/assets/demo.gif`).
  3. Leave `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml:45,49,53` unchanged because those URLs are pinned to commit `76c8c76d4ba35569f372b4d070df3c9b293761ce`.
  4. Run `bun run build` and verify `dist/` contains neither `demo.gif`, `promotional/`, `logo-transparent.png`, `logo-transparent-wide.png`, `tauri.svg`, nor `vite.svg`. Grep the tree (exempting `docs/archive/`, `CHANGELOG.md`, `docs/todo/TODO_ARCHIVE.md`, `docs/explorations/`, `docs/plans/`, and commit-pinned metainfo URLs) to confirm zero stale `public/` references remain.
  5. Commit: `chore(assets): archive unused public assets out of bundled dist`.
- Validation: `bun run build` and `bun run test:run` exit 0; none of the 6 archived asset paths exist in `dist/`.
- Notes: Do NOT set global `CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3`.

#### Task 1.4: Fix Cache Quota Exhaustion, Windows Bun Slowdown, Dead `d2` Step, Toolchain Pin, `bun` Locales, and Dependabot Grouping

- Status: COMPLETED
- Depends On: none
- Objective: Cut 3-6m of Windows Defender tar overhead, reclaim ~5.6 GiB of GitHub Actions cache quota, remove dead workflow steps, fix double Rust toolchain downloads, drop `npx tsx`, and group weekly Dependabot Actions PRs.
- Steps:
  1. In `.github/workflows/ci.yml`:
     - Remove all `Cache bun dependencies` (`~/.bun/install/cache`) steps (`ci.yml:36-41,156-161,392-397,468-473`).
     - Remove the dead `Cache D2 binary`, `Install D2`, and `Add D2 to PATH` steps (`ci.yml:97-132`); keep `Verify diagrams are up-to-date` (`ci.yml:134-135`, which runs `scripts/verify-diagrams.mjs`).
     - Change `Cache Playwright Chromium` key (`ci.yml:192`) from `playwright-chromium-1.65.1-${{ hashFiles('bun.lock') }}` to `playwright-chromium-1.65.1-${{ runner.os }}` and update its comment.
     - Add `save-if: ${{ github.ref == 'refs/heads/master' }}` to all `Swatinem/rust-cache` steps in `ci.yml` (`ci.yml:44,164,386,462`).
  2. Across `.github/workflows/{ci,release,benchmark,msstore-publish}.yml` (all 8 `dtolnay/rust-toolchain` occurrences at `ci.yml:31,151,381,450,609`, `release.yml:118`, `benchmark.yml:24`, `msstore-publish.yml:97`), replace `toolchain: stable` with `toolchain: "1.95"` matching `rust-toolchain.toml:2` (keeping `components: clippy, rustfmt` on lint and `components: llvm-tools-preview` on test).
  3. Add `scripts/check-rust-toolchain-sync.mjs` and its test `scripts/check-rust-toolchain-sync.test.mjs` asserting every `dtolnay/rust-toolchain` `toolchain:` value in `.github/workflows/*.yml` matches `channel = "..."` in `rust-toolchain.toml:2`; register npm script `"check:rust-toolchain": "node scripts/check-rust-toolchain-sync.mjs"` in `package.json`, and wire it into `scripts/quick-check.js`, `scripts/pre-commit.js`, and `ci.yml` `lint`.
  4. Add `.github/workflows/cache-cleanup.yml` triggered by `schedule:` (daily) and `workflow_dispatch:` with `permissions: { actions: write, contents: read, pull-requests: read }` that lists closed PR numbers via `gh pr list --repo "$GITHUB_REPOSITORY" --state closed --limit 50 --json number --jq '.[].number'` and deletes all caches on each ref with `gh cache delete --all --ref "refs/pull/$PR/merge" --repo "$GITHUB_REPOSITORY" --succeed-on-no-caches` (passing `GH_TOKEN: ${{ github.token }}`; never relying on `gh cache list`'s 30-item default limit or read-only fork PR tokens).
  5. In `package.json:45-46`, switch `validate:locales` to `bun scripts/validate-locales.ts` and `sync-languages` to `bun scripts/sync-languages.ts`; update the usage comments in `scripts/validate-locales.ts`, `scripts/sync-languages.ts`, and `.agents/skills/runbooks/skills/add-locale/ENTRY.md:97,111` to match.
  6. In `.github/dependabot.yml:46-65`, add a `groups:` block under `github-actions` grouping all action updates into one weekly PR (`github-actions: { patterns: ["*"] }`).
  7. Commit: `ci: remove counterproductive caches, pin Rust 1.95, and group Dependabot actions`.
- Validation: `bun run validate:locales` exits 0 in <1s; `bun run check:rust-toolchain` exits 0 (and fails when tested against a mismatched toolchain string before reverting); `bun run test:scripts` passes including `scripts/check-rust-toolchain-sync.test.mjs`; `bun run check:test-runners` and `bun run diagrams:check` exit 0; Python `yaml.safe_load` parses every edited workflow cleanly.
- Notes: `cache-cleanup.yml` becomes dispatchable once merged to `master` (verified in Task 1.7).

#### Task 1.5: Parallelize `flatpak/generate-node-sources.mjs` With Retry and Deterministic Ordering

- Status: COMPLETED
- Depends On: none
- Objective: Cut `flatpak/generate-node-sources.mjs` from 59-80s (with `ECONNRESET` failures) down to ~12s while producing deterministic, byte-identical output and adding unit test coverage.
- Steps:
  1. Capture a clean baseline output file by running existing `node flatpak/generate-node-sources.mjs package-lock.json <tmp-baseline.json> <empty-cache>` (retrying if transient `ECONNRESET` occurs).
  2. Refactor `flatpak/generate-node-sources.mjs:70-362`:
     - Add an entrypoint guard (`import.meta.url === pathToFileURL(process.argv[1]).href`) so importing the module in tests does not auto-execute CLI work.
     - Export the core generator/size-fetcher functions with an injectable `fetchSize` dependency for deterministic unit testing.
     - Resolve npm tarball sizes with bounded concurrency (default 32 workers, configurable), 3-attempt exponential backoff retry on transient network/5xx/socket errors, and deterministic output ordering matching the sequential baseline.
  3. Add unit tests at `scripts/generate-node-sources.test.mjs` (where `scripts/run-script-tests.mjs` and `scripts/check-test-runners.mjs` discover it automatically) testing retry-on-transient-error, failure after max retries, and deterministic ordering under out-of-order async completion.
  4. Verify SHA-256 of newly generated `node-sources.json` matches `<tmp-baseline.json>` byte-for-byte, then delete temporary baseline files.
  5. Commit: `perf(flatpak): parallelize generate-node-sources with retries and deterministic output`.
- Validation: SHA-256 of generated `node-sources.json` matches baseline identically; live generation finishes in <20s; `bun run test:scripts` (including `scripts/generate-node-sources.test.mjs`) and `bun run check:test-runners` exit 0.
- Notes: Keep `flatpak/generate-node-sources.mjs` zero-dependency (Node stdlib only) because `ci.yml:535` and `flathub-publish.yml:178` run it without `npm install`.

#### Task 1.6: Switch Vitest Default Environment to `happy-dom` While Pinning DOMPurify to `jsdom`

- Status: SKIPPED
- Depends On: none
- Objective: Cut local `bun run test:coverage` by ~68% (`127.4s -> ~40s`) and CI `Frontend tests` by ~50-60s while preserving `jsdom` for DOMPurify sanitization tests and benchmarks.
- Steps:
  1. Change `vitest.config.ts:13` from `environment: 'jsdom'` to `environment: 'happy-dom'` (`happy-dom` `^21.0.1` is already installed at `package.json:128`).
  2. Add `// @vitest-environment jsdom` at line 1 of `src/lib/markdown.test.ts` and `src/lib/markdown.bench.ts` permanently so DOMPurify always runs under `jsdom`.
  3. Update `benchmarks/CLAUDE.md:81` to document that `vitest.config.ts` defaults to `happy-dom` and that `markdown.bench.ts` and `markdown.test.ts` intentionally declare `// @vitest-environment jsdom` for DOMPurify.
  4. Run `bun run test:coverage` and inspect the exact failures in `src/components/overlays/preferences/PreferencesDataTab.test.tsx:50-60` and `src/components/backups/BackupsPanel.test.tsx`; fix clean `happy-dom` compatibility issues (or pin a test file to `// @vitest-environment jsdom` if it specifically exercises jsdom behavior) without weakening any assertion.
  5. Verify `bun run test:coverage` (124/124 files, 1,401/1,401 tests, thresholds met) and `bun run bench` (`markdown.bench.ts`) both pass.
  6. Commit: `perf(test): switch Vitest default environment to happy-dom and pin DOMPurify to jsdom`.
- Validation: `bun run test:coverage` exits 0 with 124/124 files passing and coverage >= thresholds in `vitest.config.ts:32-37`; `bun run bench` exits 0.
- Notes: Compare `coverage/lcov.info` line coverage against baseline to confirm no unintended drop.

#### Task 1.7: Phase 1 Changelog, PR Gate, Merge, and Post-Merge Warm CI Verification

- Status: COMPLETED
- Depends On: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6
- Objective: Verify all Phase 1 changes locally, on the PR, and on warm post-merge `master` (where `save-if: master` and `cache-cleanup.yml` activate) before starting Milestone 2.
- Steps:
  1. Add a consolidated `### Internal` bullet under `## [Unreleased]` in `CHANGELOG.md` summarizing the Phase 1 CI/build/test optimizations following `docs/best-practices/POST_TASK_BEST_PRACTICES.md §3` and `docs/best-practices/WRITING_STYLE.md`, and commit BEFORE pushing: `docs(changelog): record Phase 1 pipeline optimizations`.
  2. Run `bun run pre-commit` and `bun run coverage:diff` locally and confirm all gates pass.
  3. Request user confirmation to push the Phase 1 PR branch and open the PR. Inspect the PR `ci.yml` run (noting Rust caches will be cold on the first PR run due to profile/crate-type changes):
     - Confirm `CRAP policy gate` passes green on Linux `llvm-cov` with zero spurious regressions.
     - Confirm `Backend tests` drops to ~1m30s-2m30s (excluding cold compile) and `Build (windows-latest)` drops ~3-5m.
     - Confirm `Flatpak (x86_64)` `Generate node-sources.json` drops from 59s to <=20s.
  4. After user merges Phase 1 to `master`:
     - Dispatch `cache-cleanup.yml` via `gh workflow run cache-cleanup.yml --ref master` and verify `gh api repos/fjrevoredo/mini-diarium/actions/cache/usage` drops below 50% of 10 GiB.
     - Measure warm `ci.yml` wall-clock time on `master` (expected ~21-22m) and record exact timings via `plan-status.py note`.
- Validation: `bun run pre-commit` exits 0; Phase 1 PR and post-merge `master` `ci.yml` are green including `CRAP policy gate`; Actions cache usage <5 GiB.
- Notes: Do not start Milestone 2 workflow edits until Phase 1 is merged and CRAP parity is confirmed green on Linux CI.

### Milestone 2: Phase 2 — E2E Stall Fix, Parallel CI DAG, PR Path Gating, and Local Scripts

- Status: IN PROGRESS
- Purpose: Diagnose and eliminate ~5m of Linux E2E startup freezes, parallelize `ci.yml` PR builds with tests, add PR-only path gating across `ci.yml`/`benchmark.yml`/`codeql.yml` (keeping `master` pushes full), and parallelize local check scripts to break past 50% reduction (~9.5-11.5m full-stack PR, ~0.8m docs PR).
- Exit Criteria: Phase 2 PR is merged to `master`, Linux E2E drops from 10m09s to ~2m30s-3m00s, full-stack `ci.yml` PR completes in <=11.5m (>-67%), docs-only PR completes in <=1m (>-97%), `push` to `master` runs full unfiltered `ci.yml` and `codeql.yml` cleanly, and `docs/best-practices/CI_BEST_PRACTICES.md` + `benchmarks/CLAUDE.md` match the new workflows.

#### Task 2.1: Diagnose Linux E2E 25s and 5s Worker Freezes on Ubuntu 24.04 CI

- Status: COMPLETED
- Depends On: 1.7
- Objective: Prove the exact D-Bus/portal root cause of the 25.0s and 5.02-5.14s startup stalls in `ci.yml:617-647` before writing the permanent fix.
- Steps:
  1. Request user confirmation to push a short-lived diagnostic branch and open a **draft PR** (or temporary workflow with an explicit branch `push` trigger that builds `mini-diarium` once and runs variants A/B/C in a parallel matrix so experiments do not wait behind lint/test):
     - (A) Baseline + `dbus-monitor --session` timestamped trace around one `backup-restore.spec.ts` launch to capture the exact D-Bus service names timing out at 25s and 5s.
     - (B) `apt-get install --no-install-recommends` (verifying `webkit2gtk-driver`, `xvfb`, `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev` launch `mini-diarium` without pulling `xdg-desktop-portal*`).
     - (C) `NO_AT_BRIDGE=1` with and without `dbus-run-session`.
  2. Inspect the CI diagnostic logs, record the proven root cause and measured startup delta in `## Decision Log` (`DEC-xxx`), and remove the temporary diagnostic workflow/branch before Task 2.2.
- Validation: Diagnostic CI log identifies the exact D-Bus caller(s) for both the 25s and 5s gaps and demonstrates a passing spec launch without either freeze.
- Notes: `GTK_A11Y` is GTK4-only (app uses GTK3/WebKitGTK); `LIBGL_ALWAYS_SOFTWARE=1` does not fix `tao 0.38.0`'s 5s `portal::theme()` timeout.

#### Task 2.2: Apply Verified E2E Fix, Replace `browser.pause(5000)`, and Split E2E Into Parallel Matrix

- Status: IN PROGRESS
- Depends On: 2.1
- Objective: Cut `E2E Tests` wall-clock time from 10m09s down to ~2m30s-3m00s on Linux CI while preserving both `clean` and `stateful` lanes and Windows WebView2 local E2E reliability.
- Steps:
  1. Apply the exact environment/apt fix proven in Task 2.1 to `.github/workflows/ci.yml:617-647`.
  2. Split the `e2e` job in `.github/workflows/ci.yml:583-647` into a 2-job parallel matrix (`mode: [clean, stateful]`, `fail-fast: false`) so `clean` and `stateful` run concurrently on separate `ubuntu-24.04` runners.
  3. In `e2e/specs/helpers.ts:27-32` (`connectToApp()`), replace `await browser.pause(5000)` with a `browser.waitUntil` poll waiting for `document.readyState === 'complete' && Boolean(document.querySelector('#root.loaded')) && !document.getElementById('app-loading')` (`timeout: 10000`, `interval: 100`) so clicks never fire while `index.html`'s `#app-loading` overlay (`z-index: 9999`) is still covering `#root`; apply the same readiness poll at `e2e/specs/helpers.ts:74` (`setFeatureFlag`).
  4. Run `bun run test:e2e:local` locally on Windows WebView2 (`POST_TASK_BEST_PRACTICES.md §1 E2E rule`) to verify zero WebView2 race regressions, and update `e2e/CLAUDE.md` with the Linux E2E setup details if relevant.
  5. Commit: `perf(e2e): eliminate Linux startup stalls, poll #root.loaded readiness, and parallelize clean/stateful lanes`.
- Validation: Local `bun run test:e2e:local` passes 100% on Windows WebView2; Linux CI `E2E Tests (clean)` and `E2E Tests (stateful)` both pass in <=3m each.
- Notes: Keep `maxInstances: 1` inside `wdio.conf.ts:155` (parallelism is across the two CI jobs, not inside a single `tauri-driver` port 4444 instance).

#### Task 2.3: Restructure `ci.yml` Parallel DAG, PR-Only Path Gating, Fast PR Builds, and Update `CI_BEST_PRACTICES.md`

- Status: IN PROGRESS
- Depends On: 2.2
- Objective: Cut full-stack PR `ci.yml` wall-clock time to ~9.5-11.5m and docs/website PRs to ~0.8m while keeping `push` to `master` 100% unfiltered so `release-preflight.mjs:29` never sees a false green.
- Steps:
  1. Add a fast `changes` job in `.github/workflows/ci.yml` with `permissions: { contents: read, pull-requests: read }` using `dorny/paths-filter` pinned by full 40-char commit SHA (`if: github.event_name == 'pull_request'`). Define every job output with the exact push-fallback expression `${{ github.event_name != 'pull_request' || steps.filter.outputs.<key> == 'true' }}` so `push` to `master` unconditionally sets every output to `'true'`.
  2. Define complete PR path filters (verified against all `include_str!`, test fixtures, and config files):
     - `rust`: `crates/**`, `src-tauri/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `ci/crap-baseline.json`, `docs/user-plugins/**`, `scripts/check-crap-gate.mjs`, `scripts/normalize-crap-baseline.mjs`, `.github/workflows/ci.yml`.
     - `frontend`: `src/**`, `public/**`, `fonts/**`, `index.html`, `package.json`, `package-lock.json`, `bun.lock`, `vite.config.ts`, `vite.config.test.ts`, `vitest.config.ts`, `tsconfig.json`, `tsconfig.node.json`, `uno.config.ts`, `uno.config.test.ts`, `eslint.config.js`, `.prettierrc.json`, `.prettierignore`, `playwright.config.ts`, `tests/print/**`, `docs/brand/**`, `.github/workflows/ci.yml`.
     - `e2e`: `e2e/**`, `wdio.conf.ts`, `scripts/run-e2e.js`.
     - `scripts`: `scripts/**`, `package.json`, `.github/workflows/ci.yml`.
     - `flatpak`: `flatpak/**`, `data/linux/**`, `Cargo.lock`, `package-lock.json`, `fonts/**`, `.github/workflows/ci.yml`.
     - Derived boolean outputs: `app` = `rust == 'true' || frontend == 'true'`; `run_build_linux` = `app == 'true' || e2e == 'true'`; `run_e2e` = `app == 'true' || e2e == 'true'`.
  3. Split `lint` (`ci.yml:17-135`) into:
     - `lint-frontend` (always runs on every PR/push): runs lightweight guards (`diagrams:check`, `check:donation-addresses`, `check:build-paths`, `check:test-runners`, `check:rust-toolchain`, `check:ui-errors`, `pwsh scripts/check-no-network.ps1` — MUST stay here because it scans `src/**/*.ts(x)` too, `test:scripts`, CRAP self-tests), plus ESLint/Prettier/tsc/validate:locales when `frontend == 'true'` or `push`.
     - `lint-rust` (`if: needs.changes.outputs.rust == 'true'`): runs `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
  4. Split `test` (`ci.yml:137-363`) into parallel `test-frontend` (`if: needs.changes.outputs.app == 'true'`) and `test-backend` (`if: needs.changes.outputs.app == 'true'`, explicitly keeping `actions/setup-node` because the CRAP gate runs `node scripts/normalize-crap-baseline.mjs` and `node scripts/check-crap-gate.mjs`). Both run or skip together so `codecov.yml:3` (`after_n_builds: 2`) stays untouched.
  5. Decouple build jobs from `needs: [lint, test]` with explicit `if:` conditions on every job:
     - `build-linux` (`needs: changes`, `if: needs.changes.outputs.run_build_linux == 'true'`): on `pull_request`, pass `--bundles deb` via `tauri-action` `args:` and apply fast PR flags (`CARGO_PROFILE_RELEASE_LTO=false`, `CARGO_PROFILE_RELEASE_OPT_LEVEL=1`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=256`) plus a PR-only step appending `[profile.release.package.argon2] opt-level = 3` and `[profile.release.package.blake2] opt-level = 3` to `.cargo/config.toml` (Cargo ignores `CARGO_PROFILE_RELEASE_PACKAGE_*` env vars, so `.cargo/config.toml` is required to keep E2E unlock fast). On `push` to `master`, build full release-like AppImage + deb without PR shortcuts.
     - `build-other` (`needs: changes`, `if: needs.changes.outputs.app == 'true'`): on `pull_request`, pass `--no-bundle` on Windows (saving ~25s) and fast PR flags; on `push` to `master`, build full bundles (DMG, MSI, NSIS).
     - `flatpak` (`needs: changes`, `if: needs.changes.outputs.flatpak == 'true'`): runs on lockfile/Flatpak PRs and on every `push` to `master`.
     - `e2e` (`needs: [changes, build-linux]`, `if: needs.changes.outputs.run_e2e == 'true'`): depends on `build-linux`, so an `e2e/**`-only PR triggers `build-linux` -> `e2e` and cannot false-green.
  6. Benchmark `cache-targets: true` per OS (Linux, macOS, Windows) cleanly by either measuring two consecutive runs on `master` OR temporarily removing `save-if: master` on a measurement branch (remember `save-if: master` prevents PR runs from warming a cache); enable `cache-targets: true` ONLY on OSes where warm build time beats `cache-targets: false` and restore `save-if: master` before merge.
  7. Add final `ci-gate` job (`needs: [changes, lint-frontend, lint-rust, test-frontend, test-backend, build-linux, build-other, flatpak, e2e]`, `if: always()`) that verifies: (a) no needed job has result `failure` or `cancelled`, AND (b) every job whose `changes` output was `'true'` actually ran (`result == 'success'`, NOT `'skipped'`).
  8. Update `docs/best-practices/CI_BEST_PRACTICES.md:76-101,144` in the same PR to document parallel PR builds (with `cancel-in-progress: true`), PR-only path filtering with full `master` runs, `ci-gate` skipped-job verification, and per-OS measured `cache-targets`.
  9. Commit: `ci: parallelize CI job graph, add PR-only path filters, and update CI best practices`.
- Validation: Verify 4 scenarios on live CI: (1) full-stack PR <=11.5m with both Codecov uploads + CRAP green; (2) docs-only PR <=1m with `ci-gate` green; (3) `e2e/**`-only PR runs `build-linux` + `e2e` (not skipped); (4) `push` to `master` runs all jobs unfiltered and green.
- Notes: Ensure `.cargo/config.toml` written in PR CI is never committed and only appended inside runner workspace.

#### Task 2.4: Add Path Filters to `benchmark.yml` and PR-Only Path Filters to `codeql.yml`

- Status: IN PROGRESS
- Depends On: 1.7
- Objective: Stop ~80% of non-Rust merges from wasting 12.3m in `benchmark.yml` and stop non-matching PRs from running 7.3m Rust CodeQL analysis while keeping `push` to `master` and weekly scans 100% comprehensive.
- Steps:
  1. In `.github/workflows/benchmark.yml:6-8`, add `paths:` under `on.push` covering `crates/**`, `src-tauri/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `docs/user-plugins/**`, `benchmarks/**`, and `.github/workflows/benchmark.yml`, plus `workflow_dispatch:`.
  2. Update `benchmarks/CLAUDE.md:56` to document the path-filtered `push` trigger instead of "every push to `master`".
  3. In `.github/workflows/codeql.yml:8-47`, add a `changes` job (`dorny/paths-filter` pinned by 40-char SHA, `permissions: { actions: read, contents: read, pull-requests: read }`) that filters ONLY on `pull_request` events (`push` to `master`, `schedule`, and `workflow_dispatch` unconditionally emit all 4 languages `["actions","javascript-typescript","python","rust"]` so `cancel-in-progress: true` on a docs push can never cancel a Rust scan on `master`).
  4. On `pull_request`, map paths to languages (`actions` -> `.github/**`, `javascript-typescript` -> `src/**`, `scripts/**`, `website/**`, `e2e/**`, `flatpak/*.mjs`, `python` -> `**/*.py`, `rust` -> `crates/**`, `src-tauri/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `docs/user-plugins/**`) and guard the `analyze` job with `if: needs.changes.outputs.languages != '[]'` so an empty matrix never fails the workflow.
  5. Commit: `ci: add path filtering to benchmark and PR-only path filtering to CodeQL`.
- Validation: Non-Rust PR runs only matching CodeQL languages (<1.5m) and skips cleanly when matrix is `[]`; `push` to `master` and `workflow_dispatch` run all 4 languages; `benchmark.yml` skips docs-only merges and runs on Rust/`benchmarks/**` merges.
- Notes: Inspect GitHub Code Scanning PR check behavior when a language is skipped on the Phase 2 PR.

#### Task 2.5: Parallelize Local Developer Scripts (`quick-check.js` and `pre-commit.js`)

- Status: COMPLETED
- Depends On: 1.4, 1.6
- Objective: Cut local `bun run check` from 51.5s to ~5-6s and local `bun run pre-commit` from ~5m15s to ~1m20s without breaking `scripts/crap-advisory.test.mjs` or causing Windows spawn errors.
- Steps:
  1. Refactor `scripts/quick-check.js:18-123` to run all independent static checks (`type-check`, `lint`, `format:check`, `validate:locales`, `check:ui-errors`, `check:build-paths`, `check:donation-addresses`, `check:test-runners`, `check:rust-toolchain`) concurrently via `spawn` + `Promise.all`. Invoke scripts via `process.env.npm_execpath` (or `process.execPath` for `node` scripts) without `shell: true` so bare `bun` `.cmd` shims on Windows never fail and Node emits zero `DEP0190` warnings.
  2. Inspect `scripts/crap-advisory.test.mjs:138-149` before editing `scripts/pre-commit.js`: it asserts source markers `// 7b.`, `// 8.`, `freshBackendCoverage = ...`, `freshCoverage: freshBackendCoverage`, and `results.warnings.push` in `scripts/pre-commit.js`.
  3. Refactor `scripts/pre-commit.js:66-190` to run steps 1-5d (all fast static checks + `test:scripts` + CRAP policy self-tests) in one parallel wave, then keep steps 6 (`test:coverage`), 7 (`cargo llvm-cov nextest --workspace`), 7b (CRAP advisory), 8 (`cargo clippy`), 9 (`cargo fmt`), and 11 (patch coverage) strictly ordered with all `crap-advisory.test.mjs:138-149` markers preserved intact (and keeping heavy Vitest + Rust `llvm-cov` non-overlapping to prevent UI timeout flakes).
  4. Commit: `perf(scripts): parallelize quick-check and pre-commit static guards`.
- Validation: `bun run check` exits 0 in <8s with zero Node deprecation warnings; `bun run test:scripts` passes including `scripts/crap-advisory.test.mjs`; `bun run pre-commit` exits 0 in <100s warm.
- Notes: Preserve exact non-zero exit behavior and quick-fix hints when any single check fails.

#### Task 2.7: Turn Off the Flatpak Build Cache

- Status: IN PROGRESS
- Depends On: 1.7
- Objective: Stop `master` and each open PR from saving a Flatpak build cache of about 0.87 GiB that gives almost no speed gain, so that a few open PRs cannot fill the 10 GiB Actions cache limit. Added on 2026-12-14 at the maintainer's request.
- Steps:
  1. In the `flatpak-builder` step of `.github/workflows/ci.yml`, replace `cache-key` with `cache: false` and add a comment that gives the reason. The pinned action (`79327416609af08178ad73b352877e51450790b3`) has this input in its `action.yml`. The input also removes the `--ccache` argument.
  2. In `docs/best-practices/CI_BEST_PRACTICES.md`, add the Flatpak build to the "Mini Diarium" note about caches that are not used.
  3. Commit: `ci: turn off the Flatpak build cache`.
- Validation: The Flatpak job on the PR passes in about the Phase 1 time (7:44-8:18), and `gh api "repos/{owner}/{repo}/actions/caches?key=flatpak-builder-&ref=refs/pull/<PR>/merge"` lists no `flatpak-builder-<hash>` cache (an empty list is the passing result).
- Notes: This task runs before Task 2.6; the number is not the order. It edits the same file as Task 2.3, so do not run the two at the same time. Evidence from `ci.yml` run 49175822348: the build step took 363 s with an exact cache hit (attempt 2) and 374 s without a cache (attempt 1). On 2026-12-13 the open PRs used 5.1 GiB of caches. The existing caches need deletion or expire 7 days after their last use.

#### Task 2.6: Phase 2 Changelog, PR Gate, Merge, and Live CI Verification

- Status: IN PROGRESS
- Depends On: 2.3, 2.4, 2.5, 2.7
- Objective: Verify the combined Phase 1 + Phase 2 speedup on live GitHub Actions PRs and post-merge `master` runs, confirming >50% reduction and all repo invariants.
- Steps:
  1. Add a `### Internal` bullet under `## [Unreleased]` in `CHANGELOG.md` summarizing Phase 2 E2E, CI DAG, path-gating, and local script improvements, and commit BEFORE pushing: `docs(changelog): record Phase 2 CI DAG and E2E optimizations`.
  2. Run `bun run pre-commit`, `bun run coverage:diff`, and `bun run test:e2e:local` locally.
  3. Request user confirmation to push and open the Phase 2 PR. Verify full-stack PR <=11.5m, docs-only PR <=1m, and `e2e/**`-only PR triggers `build-linux` + `e2e`.
  4. After user merges Phase 2 to `master`, verify full unfiltered `ci.yml` and 4-language `codeql.yml` pass on `master` and record exact measured timings via `plan-status.py note`.
- Validation: Full-stack `ci.yml` PR finishes in <=11.5m (exceeding the 50% reduction target); docs-only PR finishes in <=1m; `master` push passes all jobs cleanly.
- Notes: Record per-OS `cache-targets: true` vs `false` measurements in `## Decision Log`.

### Milestone 3: Phase 3 — Release, Microsoft Store, Benchmarks, and Nix Acceleration

- Status: TO BE DONE
- Purpose: Cut secondary workflow times by 55-77% across `msstore-publish.yml`, `release.yml`, `benchmark.yml`, and `nix.yml`, and verify them after merging to `master`.
- Exit Criteria: Phase 3 PR is merged to `master`, `msstore-publish.yml` dry-run completes in <=6m reusing a `release.yml` artifact (smoke-tested on Windows), `benchmark.yml` completes in <=5.5m with all 18 expected benchmarks intact, `nix.yml` passes with tightened `src` filter and `magic-nix-cache-action`, and `release.yml` removes unshared tag caching.

#### Task 3.1: Reuse `release.yml` Windows Binary Inside `msstore-publish.yml`

- Status: TO BE DONE
- Depends On: 1.2, 3.2
- Objective: Cut `msstore-publish.yml` from 19m48s median to ~4m45s-5m30s (-75%) by reusing the Windows release binary built in `release.yml` without failing on in-progress release runs.
- Steps:
  1. In `.github/workflows/release.yml:198-208`, right after `Build Tauri app` finishes (`tauri-action` builds and bundles in one step, so copy happens post-bundle; document that the exe carries Tauri's `nsis` bundle marker and no app code reads it), copy `target/release/mini-diarium.exe` plus any top-level `target/release/*.dll` into `msix-payload/` and upload artifact `windows-msix-payload` with `retention-days: 7` on BOTH `push` (tag) and `workflow_dispatch` events. (Because this task depends on 1.2 and 3.2, no stale `mini_diarium_lib.dll` exists in `target/release/`.)
  2. In `.github/workflows/release.yml:399-408`, pass `--field release_run_id="${{ github.run_id }}"` when dispatching `msstore-publish.yml`.
  3. In `.github/workflows/msstore-publish.yml:16-36`, add `actions: read` to `permissions:` and add optional `workflow_dispatch` input `release_run_id` (default `''`).
  4. In `.github/workflows/msstore-publish.yml:89-133`, when `inputs.release_run_id` is non-empty, add a `shell: bash` step passing `RUN_ID: ${{ inputs.release_run_id }}` and `GH_TOKEN: ${{ github.token }}` via `env:` that:
     - Calls `gh run view "$RUN_ID" --repo "${{ github.repository }}" --json headSha,workflowName,jobs` (NEVER checking top-level `conclusion == 'success'` because `publish-release` dispatches `msstore-publish.yml` while `release.yml` is still in progress).
     - Asserts `workflowName == "Release"`, `headSha == "$(git rev-parse HEAD)"` (checkout is already at `inputs.tag`), and the job named `Build Release (windows)` has `conclusion == "success"`.
     - Downloads `windows-msix-payload` into `target/release/` via `gh run download "$RUN_ID" --repo "${{ github.repository }}" -n windows-msix-payload -D target/release`.
     - Skips Bun, Node, Rust toolchain, `bun install`, and `tauri build --no-bundle`, proceeding straight to `scripts/build-msix.ps1` (`msstore-publish.yml:142`).
  5. Keep the existing full-build steps gated on `inputs.release_run_id == ''` so manual branch dry runs without a `release_run_id` still work unchanged, and update `docs/releasing/RELEASING.md` to document the artifact reuse path.
  6. Commit: `ci(msstore): reuse release Windows binary instead of rebuilding cold`.
- Validation: After merge to `master` (and user confirmation for dispatch), dispatch `release.yml` (`workflow_dispatch`) followed by `msstore-publish.yml` (`dry_run: true`, passing `release_run_id` and `dry_run_version`); download the packed `.msix`, verify it installs/launches on Windows with embedded frontend working (no `ERR_CONNECTION_REFUSED`), and confirm `msstore-publish.yml` finishes in <=6m.
- Notes: Verify `scripts/build-msix.ps1:138-143` stages `mini-diarium.exe` and any sibling `*.dll` cleanly from `target/release/`.

#### Task 3.2: Clean Up `release.yml` Unshared Tag Cache and Measure Post-Phase-1 macOS Release Time

- Status: TO BE DONE
- Depends On: 1.7
- Objective: Remove structurally unshared tag-scoped cargo cache writes in `release.yml:122-135`, protect SignPath on manual `workflow_dispatch`, and decide empirically whether macOS needs a parallel split.
- Steps:
  1. Remove the broken tag-scoped `actions/cache` step at `.github/workflows/release.yml:122-135` (tag refs cannot read caches written by prior tag refs) and update `docs/releasing/RELEASING.md` accordingly.
  2. Check `.github/workflows/release.yml:213-283` (SignPath signing steps): they currently gate only on `matrix.platform == 'windows'`, meaning `workflow_dispatch` submits real SignPath signing requests. Confirm with the user whether to gate SignPath on `github.event_name == 'push'` (or add a `workflow_dispatch` boolean `sign_windows`, default `false`) so manual timing dry runs do not burn SignPath quota.
  3. After merge to `master` (with user confirmation), run one `workflow_dispatch` dry run of `release.yml` and record actual `Build Release (linux)`, `Build Release (windows)`, and `Build Release (macos)` timings.
  4. Decision gate (record in `## Decision Log`):
     - If `Build Release (macos)` is <=12m on a single runner, keep single-runner `universal-apple-darwin` to avoid a second macOS queue wait and `lipo` re-signing complexity.
     - If `Build Release (macos)` remains >14m, split into parallel `aarch64-apple-darwin` + `x86_64-apple-darwin` `--no-bundle` jobs followed by a combine job that runs `lipo`, re-signs the universal binary and `.app` bundle (ad-hoc `-`), builds the single `Mini-Diarium-${VERSION}-macos.dmg`, and verifies `publish-release` asset naming (`release.yml:351`).
  5. Commit: `ci(release): remove unshared tag cargo cache and guard SignPath on dispatch`.
- Validation: `workflow_dispatch` run of `release.yml` uploads all platform build artifacts (`release-artifacts-{linux,macos,windows}`) cleanly and completes with verified build timings.
- Notes: Keep `[profile.release]` (`opt-level = 3`, `lto = true`) untouched.

#### Task 3.3: Optimize `benchmark.yml` Compile Time, `criterion` Features, and `db_bench.rs` Setup

- Status: TO BE DONE
- Depends On: 1.2, 2.4
- Objective: Cut `benchmark.yml` runtime on Rust merges from 12.3m median down to ~4.0-5.5m without distorting measured SQLite/crypto benchmark metrics.
- Steps:
  1. In root `Cargo.toml:12-14`, add `[profile.bench]` with `lto = "thin"` (retaining inherited `opt-level = 3`) so the 5 bench executables do not run full LTO. Note in `## Decision Log` that switching from full to thin LTO introduces a one-time minor step change on the benchmark trend chart.
  2. In `src-tauri/Cargo.toml:80`, change `criterion = { version = "0.8.2", features = ["html_reports"] }` to `criterion = { version = "0.8.2", default-features = false, features = ["cargo_bench_support", "rayon"] }` (dropping default `plotters` while keeping `rayon` for Criterion's own analysis), update `Cargo.lock`, and update `benchmarks/CLAUDE.md:17` to remove or note the disabled `--output-format html` command.
  3. In `src-tauri/benches/db_bench.rs:60-71` (`bench_insert`) and `src-tauri/benches/db_bench.rs:173-189` (`bench_delete`), replace `create_database(":memory:", BENCH_PASSWORD.to_string()).unwrap()` inside `iter_batched` setup with `mini_diarium_lib::db::create_database_auto(":memory:", &[7u8; 32]).unwrap()` (public, builds full schema, zero Argon2id; preserves per-batch fresh DB isolation so `bench_insert` never measures a growing B-tree, and leaves `auth_bench.rs` untouched).
  4. Run `cargo bench --manifest-path src-tauri/Cargo.toml --benches -- --output-format bencher` locally and verify all 18 expected benchmark names emit cleanly and `db_bench` finishes in <35s.
  5. Commit: `perf(bench): use thin LTO for benches, drop criterion plotters, and use create_database_auto in db_bench setup`.
- Validation: `cargo bench --manifest-path src-tauri/Cargo.toml --benches -- --output-format bencher` exits 0 with all 18 benchmark names present and `db_bench` <35s; `Cargo.lock` committed cleanly.
- Notes: Verify `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` still pass after changing `criterion` features.

#### Task 3.4: Tighten `nix/package.nix` `src` Filter, Add `magic-nix-cache-action`, and Evaluate `crane`

- Status: TO BE DONE
- Depends On: 1.2, 1.3
- Objective: Prevent unrelated repo edits from invalidating Nix derivations and cut `nix.yml` warm builds from ~11-13m down to ~3-5m without breaking `buildNpmPackage` `postinstall` or `include_str!`.
- Steps:
  1. Tighten `src = lib.cleanSourceWith` in `nix/package.nix:28-53` to exclude `website/`, `e2e/`, `benchmarks/`, `.github/`, `flatpak/`, `msix/`, and `docs/**` EXCEPT keeping:
     - `rel == "docs" || rel == "docs/user-plugins" || lib.hasPrefix "docs/user-plugins/" rel` (Nix prunes entire subtrees if parent directory entries `docs` and `docs/user-plugins` are excluded, which would break `include_str!` at `rhai_loader/mod.rs:23` and `rhai_loader/test_support.rs:7`).
     - `.agents/skills` (OR make `scripts/sync-skills.js` exit 0 gracefully when `.agents/skills` is absent, because nixpkgs `buildNpmPackage` runs `npm rebuild` -> root `postinstall` -> `sync-skills.js`). Prefer keeping `.agents/skills` out of `src` by making `scripts/sync-skills.js` tolerate a missing `.agents/skills` directory (plus a unit test in `scripts/`), OR keep `.agents` in `src` if simpler; record the choice in `## Decision Log`.
  2. In `.github/workflows/nix.yml:37-43`, add `DeterminateSystems/magic-nix-cache-action` pinned by full 40-char commit SHA right after `cachix/install-nix-action`, setting `use-flakehub: false` and `diagnostic-endpoint: ""` (respecting privacy/no-telemetry conventions; note it shares the 10 GiB Actions cache quota).
  3. Trigger `nix.yml` twice (`workflow_dispatch` on `master` or PR touching `nix/package.nix`) to measure cold vs warm time; if warm `mini-diarium-0.9.0.drv` still exceeds 5m because `buildRustPackage` rebuilds all 383 crates monolithically, evaluate migrating `nix/package.nix` to `crane` (`buildDepsOnly` + `buildPackage`) in a dedicated follow-up commit and record the outcome in `## Decision Log`.
  4. Commit: `perf(nix): tighten source filter and add magic-nix-cache-action`.
- Validation: `nix.yml` passes green on GitHub Actions twice (cold + warm) with intact `npmDepsHash` stale-hash error handling (`nix.yml:49-68`) and measurable warm speedup.
- Notes: Keep `gh api repos/fjrevoredo/mini-diarium/actions/cache/usage` under 7 GiB after adding Nix cache.

#### Task 3.5: Phase 3 Changelog, Merge, and Live Verification

- Status: TO BE DONE
- Depends On: 3.1, 3.2, 3.3, 3.4
- Objective: Verify all Phase 3 secondary pipeline improvements on `master` and record measured results in `CHANGELOG.md`.
- Steps:
  1. Add a `### Internal` bullet under `## [Unreleased]` in `CHANGELOG.md` summarizing Phase 3 (`msstore-publish.yml`, `release.yml`, `benchmark.yml`/`db_bench.rs`, `nix.yml`) and commit BEFORE pushing: `docs(changelog): record Phase 3 release, store, benchmark, and Nix optimizations`.
  2. After user merges Phase 3 to `master`, execute the post-merge verifications for `msstore-publish.yml` (Task 3.1), `release.yml` (Task 3.2), `benchmark.yml` (Task 3.3), and `nix.yml` (Task 3.4), recording actual before/after timings via `plan-status.py note`.
- Validation: `bun run pre-commit` exits 0; all Phase 3 post-merge workflow runs pass within target times.
- Notes: None.

### Milestone 4: Cleanup And Final Verification

- Status: TO BE DONE
- Purpose: Ensure the repository contains only intentional final artifacts, all pre-flight checks pass, and the completed plan is verified before optional archival.
- Exit Criteria: Intermediate artifacts are removed, `## Pre-flight Checks` all pass, `check-plan.py` passes cleanly on the `docs/plans/` path, final before/after CI metrics are recorded, and the plan transitions to `COMPLETED` (with optional move to `docs/archive/` as the very last action).

#### Task 4.1: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 1.7, 2.6, 3.5
- Objective: Remove any temporary files created during implementation and confirm the worktree contains only intentional final changes.
- Steps:
  1. Inspect `git status --porcelain` and remove any temporary files (`src-tauri/lcov*.info`, temporary manifest copies, diagnostic workflows/scripts, baseline JSON dumps, `coverage/`, `.cargo/config.toml`).
  2. Confirm zero leftover diagnostic steps (`dbus-monitor`) remain in `.github/workflows/ci.yml`.
  3. Do NOT move `docs/plans/2026-12-13-pipeline-optimization-plan.md` yet so Task 4.2 can validate it at its canonical `docs/plans/` path.
- Validation: `git status --porcelain` shows no untracked temporary/scratch artifacts (empty output after committing intended files).
- Notes: Do not remove user-requested exploration/plan docs.

#### Task 4.2: Final Verification and Plan Retirement

- Status: TO BE DONE
- Depends On: 4.1
- Objective: Run the full repository quality gate, verify end-to-end pipeline speedup targets are achieved, and retire the completed plan.
- Steps:
  1. Run every command in `## Pre-flight Checks`.
  2. Record final verified before/after wall-clock metrics across all workflows in `## Final Verification`.
  3. Mark tasks and plan `COMPLETED` via `plan-status.py` and run `python3 .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-13-pipeline-optimization-plan.md` (must exit 0).
  4. Only after `check-plan.py` passes cleanly, move the completed plan (and companion `-notes.md`, if created) to `docs/archive/` per repo convention if requested by the user.
- Validation: Every item in `## Pre-flight Checks` passes with exit code 0, live `ci.yml` full-stack PR wall-clock reduction is >=50% (target 67-73%), and `check-plan.py` exits 0 before archival.
- Notes: Present final report using the `docs/best-practices/POST_TASK_BEST_PRACTICES.md §6` summary template.

## Project Gates

- Post-task completion checklist (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`): assess scope, add `CHANGELOG.md` `### Internal` entry, run mandatory test/lint/format checks, report using summary template.
- Local Codecov patch mirror: `bun run coverage:diff` >= 80% on all new/changed lines.
- Linux CI CRAP gate (`ci.yml:337-356`): must pass green on every PR touching Rust; never raise `ci/crap-baseline.json` in a performance/CI PR.
- Security & no-network check (`scripts/check-no-network.ps1`): must pass on every PR (including frontend-only PRs) with zero network crates added.
- Action pinning & SonarCloud hygiene (`docs/best-practices/CI_BEST_PRACTICES.md`): every third-party or new GitHub Action pinned to a 40-char commit SHA, no `curl -L`.
- Commit / push / dispatch gate: approving this plan authorizes the local commits listed in each task; pushing branches, opening/merging PRs, and dispatching `release.yml` / `msstore-publish.yml` require explicit user confirmation.

## Pre-flight Checks

Run before the plan may reach `COMPLETED`.

- [ ] `bun run pre-commit`
- [ ] `bun run coverage:diff`
- [ ] `bun run diagrams:check`
- [ ] `bun run check:test-runners`
- [ ] `bun run check:rust-toolchain`
- [ ] `bun run test:scripts`
- [ ] `bun run build`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo fmt --all --check`
- [ ] `bun run test:e2e:local`
- [ ] `python3 .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-13-pipeline-optimization-plan.md`

## Decision Log

Append an entry **before moving to the next task** whenever execution diverges from the plan, a validation failure forces adaptation, an unplanned problem is found, or a validation is deferred.

### DEC-001 — Archive Unused Public Assets and Keep Codecov `after_n_builds: 2`

- Date: 2026-12-13
- Task: planning
- Decision: Move unused `public/` assets (`demo.gif`, `promotional/`, `logo-transparent*.png`, `tauri.svg`, `vite.svg`) into `docs/archive/assets/`, and keep `codecov.yml:3` (`after_n_builds: 2`) unchanged by running both fast test jobs (`test-frontend` and `test-backend`) on all app-code PRs while skipping both on docs/website-only PRs.
- Rationale: `docs/archive/assets/` already exists in the repo; keeping both fast test jobs adds 0s to wall clock once builds run in parallel (~8-10m) and avoids Codecov `carryforward` status flicker.

### DEC-002 — Vitest 5s timeouts under CPU load are pre-existing

- Date: 2026-12-13
- Task: 1.3
- Decision: Accept Task 1.3 on the isolated green run (1401/1401).
- Rationale: The first cold test:run (180s) had 1 failure whose name was not captured. The isolated rerun passed. Four concurrent runs produced 5-10 failures each; the sampled errors were 'Test timed out in 5000ms', in tests that read nothing from public/. Load is the likely, not proven, cause of the first failure.

### DEC-003 — Add window.confirm and window.alert to the shared test setup

- Date: 2026-12-13
- Task: 1.6
- Decision: Define both in src/test/setup.ts when the DOM lacks them, instead of editing the assertions in BackupsPanel and PreferencesDataTab tests.
- Rationale: All 19 happy-dom failures cleared with this one change: happy-dom has neither function, and vi.spyOn needs one to replace.

### DEC-004 — happy-dom gain is about 10% warm locally, not 68%

- Date: 2026-12-13
- Task: 1.6
- Decision: Keep the switch, because all validations pass, and measure Frontend tests on CI in Task 1.7 before counting any saving.
- Rationale: Alternated wall times of test:coverage: happy-dom 33.5 / 36.2 / 34.6s, jsdom 87.5 (cold) / 39.4 / 38.3s. The 127.4s baseline was probably a cold or loaded run. Line coverage is identical (6217/6933, no line lost).

### DEC-005 — happy-dom reverted

- Date: 2026-12-13
- Task: 1.6
- Decision: Vitest keeps jsdom as the default environment. The maintainer approved the revert of b87e4016 on 2026-12-13.
- Rationale: No visible gain on CI (79 s against 60-95 s on master) and about 10% locally (DEC-004). It needed two test shims and a jsdom exception. DEC-003 no longer applies.

### DEC-006 — New task: only master saves the Flatpak cache

- Date: 2026-12-14
- Task: 2.7
- Decision: Add Task 2.7 to Milestone 2. The maintainer approved it on 2026-12-14.
- Rationale: Each open PR saves a Flatpak cache of about 0.87 GiB, which the daily cleanup deletes only after the PR is closed. Four or five open PRs can reach the 10 GiB limit.

### DEC-007 — Start Milestone 2 before the warm E2E measurement

- Date: 2026-12-14
- Task: 1.7
- Decision: The maintainer said on 2026-12-14 to start Milestone 2 now. The warm Build (Linux) and E2E times of Task 1.7 step 4 are deferred until packages.microsoft.com works again.
- Rationale: Phase 1 is merged, the full master run passed, and the Linux CRAP gate is clean. Only an external outage blocks the rest of the measurement.

### DEC-008 — Flatpak cache off instead of master only

- Date: 2026-12-14
- Task: 2.7
- Decision: Task 2.7 turns the Flatpak build cache off. The maintainer chose this on 2026-12-14. It replaces the master-only choice in DEC-006.
- Rationale: An exact cache hit saved only 11 s of 374 s in one comparison, and each copy uses about 0.87 GiB.

### DEC-009 — Cause of the E2E start delays: portal activation without a display

- Date: 2026-12-14
- Task: 2.1
- Decision: Install the E2E packages with --no-install-recommends and add xauth by name, so that no xdg-desktop-portal package is installed. NO_AT_BRIDGE is not needed.
- Rationale: GTK waits 25 s and tao 5 s for a portal that systemd cannot start without the Xvfb DISPLAY. Without the portal packages, both calls fail at once. dbus-run-session also removes the delay, but it keeps the portal running and adds a wrapper. xauth is only a recommended package of xvfb, and xvfb-run needs it. NO_AT_BRIDGE=1 alone changed nothing.

### DEC-010 — Close Milestone 1 with the total cache target not reached

- Date: 2026-12-14
- Task: 1.7
- Decision: Milestone 1 is complete, but the exit criterion of less than 5 GiB for all caches is not met (9.4 GiB). The warm wall time is an estimate from the longest job chain (19:50).
- Rationale: Master uses 4.3 GiB. Open PRs use the remaining 5.1 GiB, mostly Flatpak build caches, and the cleanup workflow deletes only the caches of closed PRs. Task 2.7 removes the Flatpak cache.

### DEC-011 — Accept pre-commit at 114-126 s instead of <100 s

- Date: 2026-12-14
- Task: 2.5
- Decision: Keep the parallel static wave and do not run Vitest and the Rust tests at the same time to reach the target.
- Rationale: About 106 s of the 126 s run are Vitest, the Rust test compile and the Rust tests, which the plan keeps in sequence because overlap causes UI test timeouts (DEC-002). Another session used the machine during the measurement, which can also add time.

### DEC-012 — Deviations in the CI restructure

- Date: 2026-12-14
- Task: 2.3
- Decision: cache-targets stays false without a benchmark. check:ui-errors is not added to CI. There is no scripts filter, because lint-frontend always runs the script tests. The outputs run_build_linux and run_e2e are one output named e2e.
- Rationale: Only master saves caches, and PR builds use another release profile, so PR builds cannot use target caches from master; the caches would also use the quota that Task 2.7 frees. check:ui-errors needs rg and reports success when rg is missing, so a green result would prove nothing. The two outputs had the same condition.

### DEC-013 — Live CI validation of Tasks 2.2, 2.3, 2.4 and 2.7 is deferred to Task 2.6

- Date: 2026-12-14
- Task: 2.3
- Decision: The four tasks stay IN PROGRESS until the Phase 2 PR and the master run confirm their CI criteria. Task 2.6 starts before they are COMPLETED.
- Rationale: The criteria need a pushed branch, and the push needs the maintainer's confirmation in Task 2.6 step 3.

## Final Verification

Performed in Task 4.2: all `## Pre-flight Checks` commands pass locally, live GitHub Actions runs confirm >=50% wall-clock reduction on `ci.yml` full-stack PRs (target 9.5-11.5m vs 35.2m baseline) and >95% on docs-only PRs (~0.8m), `push` to `master` runs full unfiltered `ci.yml` and `codeql.yml` cleanly, `generate-node-sources.mjs` runs in <=20s (Milestone 1, benefiting both `ci.yml` and `flathub-publish.yml`), and `msstore-publish.yml`, `release.yml`, `benchmark.yml`, and `nix.yml` meet their Milestone 3 exit criteria.

## Approval Gate

Approved by the maintainer on 2026-12-13.

## Plan Self-Check

```
$ python3 .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-13-pipeline-optimization-plan.md
W001 warning 0: Tracking says tracked but git does not track this file
0 error(s), 1 warning(s)
```

Surviving warning note: `W001` is expected while the plan awaits user approval before being staged and committed (`docs/plans/` holds tracked plans in this repo).

Run: 2026-12-13

## Execution Notes

- Start each session with `python3 .agents/skills/manual-planning/scripts/plan-status.py docs/plans/2026-12-13-pipeline-optimization-plan.md brief`. Before stopping, run `plan-status.py ... resume` and end with `Stop: <reason> — <detail>`.
- Set task status with `plan-status.py set <id> "<STATUS>"` before starting each task and immediately after its validation passes.
- Follow `Depends On`, not task numbering (Tasks 1.1-1.6 are independent and can execute in any order).
- Write a `## Decision Log` entry before moving to the next task whenever execution diverges from the plan, a diagnostic proves a different root cause (Task 2.1), or a validation is deferred.
