# Apply Dependabot dependency PRs 356-359

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, HEAD `e0501df` ("fix(i18n): correct the Chinese Flatpak spellcheck warning (TODO-0154)").
- Worktree state: clean. `git status --porcelain` produces no output. `docs/plans/` is excluded locally through `.git/info/exclude`, so this plan stays untracked and must never be staged.
- Tooling verified in this shell: bun `1.4.2`, npm `11.19.0`, node `24.21.0`, cargo `1.95.0`, rustc `1.95.0`, Python `3.13.4`, actionlint `1.7.12`. `nix` is NOT installed (`cmd.exe /c nix --version` → not recognized).
- Exact commands:
  - Type check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Unit tests: `cmd.exe /c bun run test:run`
  - Playwright print-layout tests: `cmd.exe /c bun run test:print`
  - Frontend production bundle: `cmd.exe /c bun run build`
  - Rust tests: `cargo test --workspace`
  - Rust release-like build: `cargo build -p mini-diarium --features custom-protocol`
  - Workflow lint: `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/nix.yml"`
  - E2E (builds the binary, then runs WebdriverIO): `cmd.exe /c bun run test:e2e:local`
  - Lockfile installs: `cmd.exe /c bun install` and `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`

### Incoming PRs (verified with `gh`)

| PR | Head branch | Labels | Ecosystem path | Updates (from → to) |
| --- | --- | --- | --- | --- |
| #359 | `dependabot/npm_and_yarn/prod-dependencies-eefcc6e6a7` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `browserslist` `^4.29.1`→`^4.29.4` (resolved `4.29.3`→`4.29.4`) |
| #358 | `dependabot/npm_and_yarn/dev-dependencies-e0b1238fca` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `@wdio/cli`, `@wdio/local-runner`, `@wdio/mocha-framework`, `@wdio/spec-reporter` `^10.0.0`→`^10.1.0`; `eslint` `^10.11.0`→`^10.13.0`; `jsdom` `^30.1.0`→`^30.1.3` |
| #357 | `dependabot/github_actions/cachix/install-nix-action-31.11.2` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `cachix/install-nix-action` v31.11.1 → v31.11.2 (SHA `13d8dd58`→`448cde73`, `.github/workflows/nix.yml:37`) |
| #356 | `dependabot/cargo/minor-and-patch-4bf836ff87` | `dependencies`, `rust` | cargo, `Cargo.lock` only → Lockfile-Only Procedure (`procedures/cargo.md`) | `unicode-normalization` `0.1.25`→`0.1.26` |

- None of the four is applied yet. Evidence: `package.json:85` still `"browserslist": "^4.29.1"`, `:106-109` still `^10.0.0`, `:111` still `"eslint": "^10.11.0"`, `:114` still `"jsdom": "^30.1.0"`; `.github/workflows/nix.yml:37` still `13d8dd58…`; `Cargo.lock:5104-5106` still `unicode-normalization` 0.1.25.
- No overlap: #359 touches only `browserslist`; #358 touches only `@wdio/*`, `eslint`, `jsdom`. No package is targeted at two different versions.
- No MAJOR bump in this batch: `browserslist`, `jsdom`, `unicode-normalization`, and `cachix/install-nix-action` are patches; `@wdio/*` (10.0→10.1) and `eslint` (10.11→10.13) are minors. The actions breaking-change review gate is not triggered.
- #356's lockfile diff also rewrites `tempfile`'s dependency edge `getrandom 0.3.4`→`0.4.3`. That same edge appeared in PR #352 and was not applied then: `Cargo.lock:4712` still resolves `getrandom 0.3.4`. Both `getrandom` 0.3.4 and 0.4.3 already exist in the lock (`Cargo.lock:1717`, `:1729`). `cargo update -p unicode-normalization` is scoped to one package, so the edge should not move; Task 5 records what actually happens.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Dual npm lockfiles | `bun.lock` + `package-lock.json` must both be regenerated and committed together | root `CLAUDE.md` "Updating Dependencies (npm/bun)"; `procedures/npm.md` |
| Dependabot never touches `bun.lock` | `bun install` regenerates it locally | `procedures/npm.md` Gotchas |
| CI installs with `bun install --frozen-lockfile` | a stale `bun.lock` fails every CI job (`ci.yml:53,155,379,448,600`) | `Select-String -Path .github/workflows/ci.yml -Pattern 'frozen-lockfile'` |
| npm command needs `--legacy-peer-deps` | `eslint-plugin-solid` peers on `eslint@^9`, the project uses `eslint@10` | `procedures/npm.md` Gotchas |
| npm targets are `latest` | `browserslist@4.29.4`, `eslint@10.13.0`, `jsdom@30.1.3`, `@wdio/*@10.1.0` | `npm view <pkg> version` for each |
| `@eslint/js` is not part of the PR | `devDependencies` keeps `"@eslint/js": "^10.0.1"` (resolved 10.0.1) while `eslint` moves to 10.13.0 | `package.json:94`; `node -e "require('./package-lock.json')"`; PR #358 diff |
| No Playwright bump | `@playwright/test` stays `^1.64.1`, so the CI pins at `ci.yml:165,172` must NOT change | PR #358 diff; `Select-String -Path .github/workflows/ci.yml -Pattern '1\.64\.1'` |
| Dependabot's #358 lockfile carries extra peer entries | its diff adds `peer: true` packages (`puppeteer` 25.14.0, `tailwindcss`, `zod`, `lilconfig`, `typed-query-selector`, `webdriver-bidi-protocol`) that a `--legacy-peer-deps` regeneration does not auto-install | PR #358 diff; current `package-lock.json` has no `node_modules/puppeteer` |
| Local `package-lock.json` is healthy at HEAD | every `node_modules/*` entry has `resolved` + `integrity` (0 missing) and the root version is `0.7.5` | `node -e` completeness count |
| `puppeteer` download is already disabled if it ever lands | `package.json:56-58` sets `"puppeteer": { "skipDownload": true }` | `package.json` |
| Flatpak validates lockfile integrity | it greps for `"resolved"`/`"integrity"` and then runs `npm ci --offline --legacy-peer-deps` on the node20 SDK | `.github/workflows/flathub-publish.yml:152-166`; `flatpak/io.github.fjrevoredo.mini-diarium.yml:78` |
| Node 20 in CI and Flatpak | some upgraded transitive dev packages declare `engines` ≥20.17 or ≥22; npm and bun only warn unless `engine-strict` is set | `ci.yml:351,420`; `flatpak/…yml:70`; PR #358 diff |
| `Cargo.lock` is committed at the repo root | one lockfile for the three workspace crates | root `CLAUDE.md` "Execution Environment" |
| `unicode-normalization` is a direct app-crate dependency | manifest `src-tauri/Cargo.toml:53` declares `unicode-normalization = "0.1"` | `grep`; `Cargo.lock:2664` |
| actionlint is clean at HEAD | `actionlint .github/workflows/ci.yml .github/workflows/nix.yml` exits 0 | `cmd.exe /c actionlint …` |
| npmDepsHash follows `package-lock.json` | `nix/package.nix:63` holds the hash; Windows cannot compute it, and the Nix CI workflow prints the new one after push | `procedures/npm.md` Phase 3 step 4 / Phase 5; `nix --version` (not installed) |
| Git identity | `Francisco J. Revoredo <fjrevoredo@gmail.com>` | `git config user.name` / `user.email` |

### Hard constraints

1. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock` — hand edits desynchronise the two npm lockfiles and break the Flatpak `npm ci --offline` path.
2. Do not touch the Playwright CI pins in `.github/workflows/ci.yml` — this batch does not bump `@playwright/test`, and an unrelated pin change would make CI restore the wrong browser revision.
3. Do not bump `@eslint/js` — it is not in #358, and adding an unbudgeted bump mixes ecosystems inside one dependency commit.
4. Never run `git add -A` or `git commit` without a pathspec — the plan file is untracked and any future user scratch file must not enter a dependency commit.
5. Use the user's git identity (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author trailer. Do not push; the runbook leaves pushing to the user.
6. If `cargo update` produces a non-additive change to any `windows-*` or `webview2-com` package version, abort Task 5 and surface it — Tauri's transitive crates own those types, and a mismatch fails compilation.
7. The regenerated `package-lock.json` must keep `resolved` + `integrity` on every `node_modules/*` entry and must not gain `node_modules/puppeteer` — the Flatpak build installs with scripts enabled, so a Puppeteer entry would try to download Chromium inside the sandbox.
8. `npmDepsHash` cannot be refreshed on Windows; after the user pushes, the Nix CI job prints the new hash and a follow-up commit applies it (runbook Phase 5).

## Goal

Integrate the four open Dependabot PRs (#356, #357, #358, #359) into the local `master` worktree: bump the npm manifest, regenerate both npm lockfiles, move the `cachix/install-nix-action` pin, refresh the Cargo lockfile for `unicode-normalization`, validate all three ecosystems (including the local E2E lane), and record the batch in the CHANGELOG with scoped commits. No push.

## Scope

- npm bumps from #358 and #359 in `package.json`, with regenerated `bun.lock` and `package-lock.json`.
- The `cachix/install-nix-action` pin in `.github/workflows/nix.yml`.
- Cargo lockfile-only bump from #356 in the repo-root `Cargo.lock` (no manifest change).
- One `### Internal` CHANGELOG bullet under `## [0.7.6] - Unreleased`.
- Four local commits: npm (3 files), cargo (`Cargo.lock`), actions (`nix.yml`), changelog.

## Non-Goals

- Pushing, merging, closing, or commenting on the Dependabot PRs.
- Editing `nix/package.nix` `npmDepsHash` (Windows host; see Hard constraint 8).
- Any Cargo manifest change (`src-tauri/Cargo.toml:53` stays `"0.1"`).
- Any change under `.github/workflows/` other than the single `nix.yml` pin.
- Touching the plan file, application source, or unrelated lockfile entries outside the semver ranges these PRs cover.

## Assumptions

- The npm registry versions verified above stay available, so `bun install` resolves the PR targets and `bun install --frozen-lockfile` stays satisfiable.
- `bun install` may refresh other in-range packages; that is expected and matches the dual-lockfile procedure. Any drift is recorded in the Decision Log.
- The regenerated `package-lock.json` will differ from #358's committed lockfile because `--legacy-peer-deps` does not auto-install peer packages. The local regeneration is authoritative (runbook Phase 1 step 2: ignore lockfile hunks).
- The engine warnings from transitive dev packages (`safaridriver` and friends requiring node ≥22) do not fail `npm ci --legacy-peer-deps` on the node20 SDK; no package sets `engine-strict`.
- `cargo update -p unicode-normalization` stays inside the `"0.1"` requirement, and the `tempfile`→`getrandom` edge does not move. If it moves, Task 5 records it and validates the build.
- The local E2E lane completes on this machine (the same lane passed on 2026-10-22 for the #351-#353 batch).

## Open Questions

- None. No major bump, no conflicting target, and no manifest change requires a maintainer decision. The user asked to update every open dependency PR.

## Tasks

### Task 1: Apply npm version bumps

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches the union of PR #358 and PR #359 version strings, with no other edits.
- Steps:
  1. In `dependencies` (`package.json:85`), set `browserslist` to `^4.29.4`.
  2. In `devDependencies` (`package.json:106-109`), set `@wdio/cli`, `@wdio/local-runner`, `@wdio/mocha-framework`, and `@wdio/spec-reporter` to `^10.1.0`.
  3. Set `eslint` to `^10.13.0` (`package.json:111`) and `jsdom` to `^30.1.3` (`package.json:114`).
  4. Leave `"@eslint/js": "^10.0.1"`, `@wdio/types`, key order, formatting, `overrides`, scripts, and every unrelated dependency untouched.
- Validation:
  - `git diff --numstat -- package.json` prints `7	7	package.json`.
  - `Select-String -Path package.json -Pattern '"browserslist": "\^4\.29\.4"','"eslint": "\^10\.13\.0"','"jsdom": "\^30\.1\.3"'` returns one match per pattern.
  - `Select-String -Path package.json -Pattern '"@eslint/js": "\^10\.0\.1"','"@wdio/types": "\^10\.0\.0"'` still returns one match per pattern.
  - `Select-String -Path package.json -Pattern '"browserslist": "\^4\.29\.1"','"eslint": "\^10\.11\.0"','"jsdom": "\^30\.1\.0"','/@wdio/(cli|local-runner|mocha-framework|spec-reporter)": "\^10\.0\.0"'` returns nothing (no-match exits 1 — that exit code is the PASS condition).
- Notes: Only version strings change. `@wdio/types` is deliberately left at `^10.0.0` because #358 does not bump it.

### Task 2: Regenerate both lockfiles

- Status: COMPLETED
- Depends On: 1
- Objective: `bun.lock` and `package-lock.json` resolve the new manifest ranges and agree with each other.
- Steps:
  1. Run `cmd.exe /c bun install`.
  2. Run `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`.
  3. Do not edit either lockfile by hand.
- Validation: both commands exit 0; `git diff --stat` lists `package.json`, `bun.lock`, and `package-lock.json` and nothing else.
- Notes: `--package-lock-only` keeps `node_modules/` untouched in the common case; `--legacy-peer-deps` is mandatory. If `bun install` reports `incorrect peer dependency`, diagnose before continuing (runbook Phase 4 step 1).

### Task 3: Verify lockfile contents and Flatpak integrity

- Status: COMPLETED
- Depends On: 2
- Objective: Both lockfiles resolve every bumped package as expected, `package-lock.json` keeps complete integrity metadata, and no Puppeteer entry appears.
- Steps:
  1. Print the resolved versions from `package-lock.json`:
     ```bash
     node -e "const l=require('./package-lock.json'); ['browserslist','eslint','jsdom','@wdio/cli','@wdio/local-runner','@wdio/mocha-framework','@wdio/spec-reporter','@eslint/js','webdriverio'].forEach(p=>console.log(p, l.packages['node_modules/'+p] && l.packages['node_modules/'+p].version))"
     ```
  2. Assert: `browserslist` `4.29.4`; `eslint` `10.13.0`; `jsdom` `30.1.3`; every `@wdio/*` `10.1.0`; `@eslint/js` unchanged at `10.0.1`; `webdriverio` at least `10.1.0`.
  3. Grep `bun.lock` for the same resolutions, for example `Select-String -Path bun.lock -Pattern '"browserslist@4.29.4"','"eslint@10.13.0"','"jsdom@30.1.3"','"@wdio/cli@10.1.0"' -SimpleMatch` (one match per pattern).
  4. Confirm the root `"version"` in `package-lock.json` is `0.7.5`, matching `package.json`.
  5. Run the completeness and Puppeteer checks:
     ```bash
     node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(nm.length+' entries, '+c.length+' with resolved+integrity');console.log('puppeteer present:', !!l.packages['node_modules/puppeteer'])"
     ```
- Validation: step 2 assertions hold; step 3 finds the expected entries in `bun.lock`; the two counts in step 5 are equal and `puppeteer present: false`. If any entry lacks `resolved`/`integrity`, delete `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then `cmd.exe /c bun install`, and repeat.
- Notes: The completeness check protects the Flatpak `npm ci --offline` build; the Puppeteer check keeps a Chromium download out of the Flatpak sandbox (Hard constraint 7).

### Task 4: Apply the GitHub Actions pin bump

- Status: COMPLETED
- Depends On: none
- Objective: `.github/workflows/nix.yml` pins `cachix/install-nix-action` to v31.11.2 and the workflow still lints cleanly.
- Steps:
  1. Change `.github/workflows/nix.yml:37` from `cachix/install-nix-action@13d8dd58da0234aa297dedd986986ccb8e7f3e24 # v31` to `cachix/install-nix-action@448cde739abec1eaf0646249e3d25bb8d9bc7702 # v31`.
  2. Keep the `with:` block, comments, and every surrounding line unchanged.
  3. Run `cmd.exe /c "actionlint .github/workflows/nix.yml"`.
- Validation:
  - `Select-String -Path .github/workflows/nix.yml -Pattern '448cde739abec1eaf0646249e3d25bb8d9bc7702','13d8dd58da0234aa297dedd986986ccb8e7f3e24'` returns exactly one match, and it is the `448cde73` line.
  - `git diff --numstat -- .github/workflows/nix.yml` prints `1	1	.github/workflows/nix.yml`.
  - `actionlint` exits 0 for that file.
- Notes: Patch-level action bump; no runner or input changes. Affected file: `.github/workflows/nix.yml` only.

### Task 5: Apply the Cargo lockfile bump and validate

- Status: COMPLETED
- Depends On: none
- Objective: `Cargo.lock` resolves `unicode-normalization` 0.1.26 without touching any manifest, and the workspace builds and tests cleanly.
- Steps:
  1. From the repo root, run `cargo update -p unicode-normalization --precise 0.1.26`.
  2. Inspect `git diff Cargo.lock` for the expected `version`/`checksum` change and for any `windows-*` / `webview2-com` package version change or a moved `tempfile`→`getrandom` edge.
  3. Run `cargo test --workspace`.
  4. Run `cargo build -p mini-diarium --features custom-protocol`.
- Validation:
  - The update command exits 0.
  - `Select-String -Path Cargo.lock -Pattern 'name = "unicode-normalization"' -Context 0,2` shows `version = "0.1.26"` and checksum `75cd3fb03d5288b3ba9a1ee103ac7e9cbb59f0b03d64f8ddfcc04dd42758a85d`.
  - `git diff --stat` shows only `Cargo.lock`.
  - No `windows-*` or `webview2-com` package gains or changes a version.
  - `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` exit 0.
- Notes: PR #356 touches `Cargo.lock` only, so this is the runbook's Lockfile-Only Procedure. If the `tempfile`→`getrandom` edge moves, record it in the Decision Log and rely on the test/build results. If a non-additive `windows-*` / `webview2-com` change appears, stop and surface it (Hard constraint 6).

### Task 6: Run the JS validation suite

- Status: COMPLETED
- Depends On: 2
- Objective: The frontend type-checks, lints, and passes its unit tests with the new dependency set.
- Steps:
  1. Run `cmd.exe /c bun run type-check`.
  2. Run `cmd.exe /c bun run lint`.
  3. Run `cmd.exe /c bun run test:run`.
- Validation: all three commands exit 0. Record the lint warning count (expected: 0 errors, 7 pre-existing complexity warnings) and the Vitest file/test counts.
- Notes: A failure in `test:run` is the abort condition for the `eslint`/`jsdom`/`@wdio` bumps; diagnose before changing anything.

### Task 7: Run the local E2E suite

- Status: COMPLETED
- Depends On: 2, 5, 6
- Objective: The full WebdriverIO suite passes against a release binary built from the updated workspace, covering the `@wdio/*` 10.1.0 family.
- Steps:
  1. Run `cmd.exe /c bun run test:e2e:local` (builds the release binary via `bun run tauri build`, then runs the clean-mode suite; expect several minutes).
  2. If the run fails, diagnose whether the failure is dependency-related before changing any test. Record the finding in the Decision Log.
- Validation: command exits 0; the script prints `✔ E2E tests passed`; the wdio summary reports 0 failing tests.
- Notes: The repo rule says a dependency-update scope runs the local lane (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`). This batch bumps the WebdriverIO family, so the lane is the direct proof for #358.

### Task 8: Add the CHANGELOG entry and create scoped commits

- Status: COMPLETED
- Depends On: 3, 4, 5, 7
- Objective: The batch is recorded under `## [0.7.6] - Unreleased` and the work is split into scoped commits.
- Steps:
  1. Add one `### Internal` bullet in `CHANGELOG.md` after the existing #351-#353 bullet, naming Dependabot #356, #357, #358, and #359 and summarizing the npm, actions, and Cargo bumps. Follow `docs/best-practices/WRITING_STYLE.md` (no em dashes as connectors).
  2. Confirm `git config user.name` / `user.email`; export `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` for the commits.
  3. Commit 1, npm: `git commit -m "Dependency Update: bump npm and bun dependencies (#358, #359)" -m "browserslist 4.29.4, @wdio/* 10.1.0, eslint 10.13.0, jsdom 30.1.3. Regenerates both lockfiles. nix/package.nix npmDepsHash refresh omitted (Linux+Nix only); the Nix CI workflow prints the new hash after push." -- package.json bun.lock package-lock.json`.
  4. Commit 2, cargo: `git commit -m "Dependency Update: bump Cargo.lock dependencies (#356)" -m "unicode-normalization 0.1.26. No manifest change." -- Cargo.lock`.
  5. Commit 3, actions: `git commit -m "Dependency Update: bump cachix/install-nix-action to 31.11.2 (#357)" -- .github/workflows/nix.yml`.
  6. Commit 4, changelog: `git commit -m "docs(changelog): record dependency updates #356-#359" -- CHANGELOG.md`.
  7. Do not stage the plan file or any scratch file.
- Validation: `git log --oneline -4` shows the four commits; `git show --stat --format=%s HEAD~3..HEAD` shows exactly 3 files, 1 file, 1 file, and 1 file; `git status --porcelain` prints nothing.
- Notes: The pre-commit hook formats staged `src/**` and `src-tauri/**` files only; none of this change set matches those globs, so it is a no-op.

### Task 9: Cleanup intermediate artifacts

- Status: COMPLETED
- Depends On: 8
- Objective: Remove artifacts created only to support implementation.
- Steps:
  1. Remove any temporary files this run created (PR diff captures under `$env:TEMP`, scratch notes).
  2. Inspect `git status --short`; confirm it prints nothing (the plan file stays invisible because `docs/plans/` is locally excluded).
  3. Keep maintainable tests, fixtures, docs, and generated files that are part of the repository contract.
- Validation: `git diff --stat` is empty and `git status --porcelain` prints nothing.
- Notes: Do not remove user-provided files. Do not archive the plan unless the user asks.

### Task 10: Final verification

- Status: COMPLETED
- Depends On: 9
- Objective: Validate the integrated change after cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Re-read `## Final Verification` and confirm each decisive signal.
  3. Fix failures and rerun until verification passes, or record the blocker.
- Validation: every pre-flight command exits 0 and the decisive lockfile/manifest greps match.
- Notes: The npmDepsHash follow-up stays deferred until after the user pushes (Hard constraint 8).

## Project Gates

- **Post-task checklist, dependency-update scope**: full test suite + type-check + lint are mandatory (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:20`).
- **E2E rule**: a dependency-update scope runs `cmd.exe /c bun run test:e2e:local` locally (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`); Task 7 satisfies it.
- **Command wrappers**: project commands run via `cmd.exe /c ...`; `cargo` runs bare from the repo root. Backend tests must use `--workspace`.
- **Commit contract**: `Dependency Update: <short-summary>` for dependency commits; user identity (no LLM author, no co-author); no push (`procedures/npm.md` Phase 4 step 6).
- **Commit scoping**: one ecosystem per commit; always commit with explicit pathspecs (Hard constraint 4).
- **CHANGELOG**: required; one `### Internal` entry under the unreleased `0.7.6` block (`CHANGELOG.md:37-46`).
- **Dual lockfiles**: `bun.lock` and `package-lock.json` are committed in the same change set (root `CLAUDE.md`).
- **npmDepsHash**: deferred until after the user pushes (Windows host; runbook Phase 5).
- **Formatting hooks**: `.githooks/pre-commit` formats staged `src/**` and `src-tauri/**` files only, so it is a no-op here; do not bypass it.
- **Coverage/CRAP gates**: unaffected (no source lines change).
- **Docs**: no user-facing behavior changes, so no `website/docs-src/` update is required.

## Pre-flight Checks

Run before the plan may reach `COMPLETED`. This is a named checklist of this project's actual
commands, distinct from per-task validation: per-task validation proves one task worked, these
prove the repository as a whole is in a shippable state.

- [x] `cmd.exe /c bun run type-check` (exit 0, no diagnostics)
- [x] `cmd.exe /c bun run lint` (0 errors, 7 pre-existing complexity warnings)
- [x] `cmd.exe /c bun run test:run` (117 files, 1312 tests)
- [x] `cmd.exe /c bun run test:print` (1 passed, 1.7 s)
- [x] `cmd.exe /c bun run build` (exit 0)
- [x] `cargo test --workspace` (320 core + 593 app + 42 crypto tests, 0 failed)
- [x] `cargo build -p mini-diarium --features custom-protocol` (exit 0)
- [x] `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/nix.yml"` (exit 0)
- [x] `cmd.exe /c bun run test:e2e:local` (6/6 spec files, 100% completed)
- [x] `git status --porcelain` prints nothing

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what the plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

_No entries yet — the section is append-only._

### DEC-001 — Transitive churn from the @wdio 10.1.0 bump is accepted

- Date: 2026-10-26
- Task: 2
- Decision: The regenerated lockfiles carry 142 transitive version changes beyond the seven direct bumps (for example `inquirer` 12→14, `@inquirer/*` 1.x/3.x→2.x/4.x, `hosted-git-info` 8→9, `safaridriver` 2→3, `create-wdio`'s `ejs` 3→7). They were accepted without pinning anything back.
- Rationale: the runbook's npm procedure regenerates the lockfile locally instead of copying Dependabot's, and `@wdio/*` 10.1.0 resolves its own newer dependency set (`@wdio/cli` declares `inquirer ^14`, `read-package-up ^12`, `chalk ^6`). The versions are in-range for their parents, `bun install` reported no `incorrect peer dependency`, both lockfiles agree, and `package-lock.json` keeps complete `resolved`/`integrity` metadata with no `puppeteer` entry. Task 6 and Task 7 prove the result.

### DEC-002 — PR #356's extra `tempfile`→`getrandom` edge change was not applied

- Date: 2026-10-26
- Task: 5
- Decision: `Cargo.lock` carries only the `unicode-normalization` 0.1.25→0.1.26 change. The `tempfile` dependency edge stays on `getrandom 0.3.4`, unlike Dependabot's PR diff, which also rewrites that edge to `getrandom 0.4.3`.
- Rationale: the runbook's Lockfile-Only Procedure scopes the update with `cargo update -p unicode-normalization`, so unrelated edges do not move. That edge was already offered in PR #352 and deliberately not applied then, and both `getrandom` versions already exist in the tree. The resulting `Cargo.lock` diff is minimal, `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` both pass, and no `windows-*`/`webview2-com` version changed.


### DEC-003 — `npmDepsHash` refreshed after the push, from the Nix CI annotation

- Date: 2026-10-26
- Task: 10 (post-push follow-up, runbook Phase 5)
- Decision: The first pushed batch failed the Nix job with `npmDepsHash is stale. Set it to sha256-kR7MSONgRwKhLNU46fm/7eF80hb7PKkutmgW021wtD4=`. `nix/package.nix:63` now carries that hash and the change ships as the separate commit `chore(nix): refresh npmDepsHash`.
- Rationale: the hash depends on the new `package-lock.json`, and `nix` is not installed on this Windows host, so the runbook defers it to the CI annotation. Keeping it as a separate commit preserves the one-ecosystem-per-commit rule.

## Final Verification

The end-to-end check is Task 10 with the full `## Pre-flight Checks` list. The decisive signals are:
both lockfiles list `browserslist` 4.29.4, `eslint` 10.13.0, `jsdom` 30.1.3, and the `@wdio/*` family
at 10.1.0; `package-lock.json` keeps `resolved` + `integrity` on every entry and has no Puppeteer
entry; `.github/workflows/nix.yml` pins `cachix/install-nix-action` v31.11.2; `Cargo.lock` lists
`unicode-normalization` 0.1.26 with no `windows-*` version change; the unit, print-layout, build,
Rust, and E2E suites pass; and the worktree is clean apart from the locally excluded plan file.

## Approval Gate

Approved by the user on 2026-10-26.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" "docs/plans/2026-10-26-apply-dependabot-dependency-prs-356-359-plan.md" --dir docs/plans
0 error(s), 0 warning(s)
```

Run: 2026-10-26

## Execution Notes

- Update task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
