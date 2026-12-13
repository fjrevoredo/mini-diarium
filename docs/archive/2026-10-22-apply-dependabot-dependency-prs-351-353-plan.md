# Apply Dependabot dependency PRs 351-353

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, HEAD `7cdce0a` ("docs(skills): harden dependency PR runbook for lockstep peers and actionlint").
- Worktree state: clean except one pre-existing untracked file, `docs/pr-344-analysis.md`. It belongs to the user; do not edit, stage, or delete it.
- This plan lives in `docs/plans/`, which `.git/info/exclude:18` excludes locally. It stays untracked and must never be staged.
- Stack and pinned tooling (verified in this shell): bun `1.4.2`, npm `11.19.0`, node `24.21.0`, cargo `1.95.0`, Python `3.13.4`, actionlint `1.7.12`. `nix` is NOT installed.
- Exact commands:
  - Type check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Unit tests: `cmd.exe /c bun run test:run`
  - Playwright print-layout tests: `cmd.exe /c bun run test:print`
  - Workflow lint: `actionlint` (repo-wide, exits 0 at HEAD) or `actionlint .github/workflows/ci.yml`
  - Rust tests: `cargo test --workspace`
  - Rust release-like build: `cargo build -p mini-diarium --features custom-protocol`
  - E2E (builds the binary, then runs WebdriverIO): `cmd.exe /c bun run test:e2e:local`
  - Frontend production bundle: `cmd.exe /c bun run build`

### Incoming PRs (verified with `gh`)

| PR | Head branch | Labels | Ecosystem path | Updates (from → to) |
| --- | --- | --- | --- | --- |
| #353 | `dependabot/npm_and_yarn/prod-dependencies-047881a733` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | The nine `@tiptap/*` packages: `3.31.4`→`3.32.0` (`extension-text-style` is an exact pin, the other eight use `^`) |
| #351 | `dependabot/npm_and_yarn/dev-dependencies-eab858364f` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `@testing-library/user-event` `^14.6.7`→`^14.6.8`; `@playwright/test` `^1.64.0`→`^1.64.1`; `undici` `^8.11.2`→`^8.12.1` |
| #352 | `dependabot/cargo/minor-and-patch-ebc1748b99` | `dependencies`, `rust` | cargo, `Cargo.lock` only → Lockfile-Only Procedure (`procedures/cargo.md`) | `tauri` 2.12.3→2.12.4; `sha2` 0.11.0→0.11.1; the lockfile diff also carries their Tauri companions (`tauri-runtime` 2.12.1→2.12.2, `tauri-runtime-wry` 2.12.1→2.12.3) and dependency-edge changes (`windows-sys` 0.60.2→0.61.2, `tempfile`'s `getrandom` 0.3.4→0.4.3) |

- None of the three is applied yet: `package.json` still holds `3.31.4`, `^14.6.7`, `^1.64.0`, `^8.11.2`; `Cargo.lock` still resolves `tauri` 2.12.3 and `sha2` 0.11.0.
- There is no overlap between #353 and #351, and no conflicting version target anywhere.
- No github-actions PR is open, so `procedures/actions.md` does not apply.
- No MAJOR bump is in this batch: Tiptap is a minor (3.31→3.32), Playwright and user-event are patches, `undici` is a minor (8.11→8.12), `tauri` and `sha2` are patches. No breaking-change review gate is triggered.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Dual npm lockfiles | `bun.lock` + `package-lock.json` must both be regenerated and committed together | root `CLAUDE.md` "Updating Dependencies (npm/bun)"; `procedures/npm.md` |
| Dependabot never touches `bun.lock` | `bun install` regenerates it locally | `procedures/npm.md` Gotchas |
| npm command needs `--legacy-peer-deps` | `eslint-plugin-solid` peers on `eslint@^9`, the project uses `eslint@10` | `procedures/npm.md` Gotchas |
| Tiptap is a lockstep monorepo | all nine `@tiptap/*` packages must resolve to one version, or TypeScript sees duplicate incompatible types | `procedures/npm.md` Gotchas |
| Tiptap target is current | the npm registry reports `@tiptap/core@3.32.0` and `@tiptap/extension-text-style@3.32.0` as `latest`, so caret ranges cannot drift past the PR target | `npm view @tiptap/core version`; `npm view @tiptap/extension-text-style version` |
| Other targets are current | `@testing-library/user-event@14.6.8`, `@playwright/test@1.64.1` are `latest`; `undici` `latest` is `8.12.3`, so `^8.12.1` resolves one patch above the PR target | `npm view <pkg> version` |
| Playwright CI pins | `.github/workflows/ci.yml:165` (cache key) and `:172` (`bunx playwright@... install`) must both move to the `@playwright/test` version, or CI installs the old browser revision and "Print layout tests" fails | `procedures/npm.md` Gotchas |
| Cargo.lock is committed at the repo root | one lockfile for the three workspace crates | root `CLAUDE.md` "Execution Environment" |
| `sha2` has two locked versions | `sha2` 0.10.9 and 0.11.0 coexist; the update must target `sha2@0.11.0` | `Select-String -Path Cargo.lock -Pattern 'name = "sha2"'` |
| `windows-sys` 0.60.2 and 0.61.2 both already exist in the lockfile | #352 only rewrites dependency edges from 0.60.2 to 0.61.2; it adds no new `windows-*` package version | read of `pr352.diff`; `Select-String -Path Cargo.lock -Pattern 'name = "windows-sys"'` |
| npmDepsHash follows `package-lock.json` | Windows cannot compute it; the Nix CI workflow prints the new hash after push | `procedures/npm.md` Phase 3 step 4 / Phase 5; `nix --version` (not installed) |
| actionlint is clean at HEAD | repo-wide `actionlint` exits 0 (the old `indexnow.yml` error was fixed in `471797f`) | `actionlint` |
| Playwright browser cache | `%LOCALAPPDATA%\ms-playwright` holds chromium revisions 1208/1234/1243/1248; the revision required by 1.64.1 is checked in Task 6 | `Get-ChildItem $env:USERPROFILE\AppData\Local\ms-playwright` |
| Local E2E lane | `bun run test:e2e:local` = `bun run tauri build` + `bun run test:e2e`; `tauri-driver` and cached msedgedriver are present on this machine | `scripts/e2e-local.js:45-51`; prior local runs |

### Hard constraints

1. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock`; regenerate them with the documented commands — hand edits desynchronise the two npm lockfiles and break the Flatpak `npm ci --offline` path.
2. Keep all nine `@tiptap/*` packages on one version (3.32.0) — a split family produces duplicate copies with incompatible TypeScript types (`TS2322`).
3. Bump both Playwright CI pins in the same change set as `@playwright/test` — a lagging pin makes the CI "Print layout tests" step fail with `Executable doesn't exist at .../chrome-headless-shell-...`.
4. Never run `git add -A` or `git commit` without a pathspec — `docs/pr-344-analysis.md` is user work and must not enter a dependency commit.
5. Use the user's git identity (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author trailer. Do not push; the runbook leaves pushing to the user.
6. If `cargo update` produces a non-additive change to any `windows-*` or `webview2-com` package version, abort Task 7 and surface it — Tauri's transitive crates own those types, and a mismatch fails compilation.
7. `npmDepsHash` cannot be refreshed on Windows; after the user pushes, the Nix CI job prints the new hash and a follow-up commit applies it (runbook Phase 5).

## Goal

Integrate the three open Dependabot PRs (#351, #352, #353) into the local `master` worktree: bump the npm manifests, regenerate both lockfiles, keep the Playwright CI pins aligned, refresh the Cargo lockfile, validate every ecosystem (including the local E2E lane), and record the batch in the CHANGELOG with scoped commits. No push.

## Scope

- npm bumps from #353 and #351 in `package.json`, with regenerated `bun.lock` and `package-lock.json`.
- The Playwright CI pins in `.github/workflows/ci.yml` (cache-key suffix and install version).
- Cargo lockfile-only bumps from #352 in the repo-root `Cargo.lock` (no manifest changes).
- One `### Internal` CHANGELOG bullet under `## [0.7.6] - Unreleased`.
- Three local commits: npm (4 files), cargo (`Cargo.lock`), changelog.

## Non-Goals

- Pushing, merging, or closing the Dependabot PRs.
- Editing `nix/package.nix` `npmDepsHash` (Windows host; see Hard constraint 7).
- Any Cargo manifest change.
- Touching `docs/pr-344-analysis.md`, the plan file, application source, or unrelated lockfile entries outside the semver ranges these PRs cover.
- Archiving this plan to `docs/archive/` (working plans stay untracked until the user asks for archival).

## Assumptions

- The npm registry versions verified above stay available, so `bun install` resolves the PR targets and `undici` resolves to 8.12.3 within `^8.12.1`.
- `bun install` may refresh other in-range packages; that is expected and matches the dual-lockfile procedure. Any such drift is recorded in the Decision Log.
- The cached Playwright chromium revision satisfies 1.64.1, or the browser can be installed; otherwise Task 6 defers the print-layout run to CI with a recorded decision.
- The local E2E lane completes on this machine (the same lane passed on 2026-10-22 for the #345-#350 batch).
- No `windows-*` / `webview2-com` package version changes beyond the existing 0.60.2→0.61.2 edge rewrite; Task 7 re-checks the locally regenerated lockfile.

## Open Questions

- None. No major bump, no conflicting target, and no manifest change requires a maintainer decision. The user requested integration of every open update.

## Tasks

### Task 1: Apply npm version bumps

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches the union of PR #353 and PR #351 version strings, with no other edits.
- Steps:
  1. In `dependencies` (`package.json:76-84`), set `@tiptap/core`, `@tiptap/extension-color`, `@tiptap/extension-highlight`, `@tiptap/extension-image`, `@tiptap/extension-placeholder`, `@tiptap/extension-text-align`, `@tiptap/pm`, and `@tiptap/starter-kit` to `^3.32.0`, and `@tiptap/extension-text-style` to the exact pin `3.32.0`.
  2. In `devDependencies`, set `@testing-library/user-event` to `^14.6.8`, `@playwright/test` to `^1.64.1`, and `undici` to `^8.12.1`.
  3. Leave key order, formatting, `overrides`, scripts, and every unrelated dependency untouched.
- Validation:
  - `git diff --numstat -- package.json` prints `12	12	package.json`.
  - `Select-String -Path package.json -Pattern '"@tiptap/extension-text-style": "3\.32\.0"','"@testing-library/user-event": "\^14\.6\.8"','"@playwright/test": "\^1\.64\.1"','"undici": "\^8\.12\.1"'` returns one match per pattern.
  - `Select-String -Path package.json -Pattern '3\.31\.4','\^14\.6\.7','\^1\.64\.0','\^8\.11\.2'` returns nothing (no-match exits 1 — that exit code is the PASS condition).
- Notes: Only version strings change. `@tiptap/extension-text-style` stays an exact pin because upstream publishes it that way in this repo's manifest.

### Task 2: Regenerate both lockfiles

- Status: COMPLETED
- Depends On: 1
- Objective: `bun.lock` and `package-lock.json` resolve the new manifest ranges and agree with each other.
- Steps:
  1. Run `cmd.exe /c bun install`.
  2. Run `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`.
  3. Do not edit either lockfile by hand.
- Validation: both commands exit 0; `git diff --stat` lists `package.json`, `bun.lock`, and `package-lock.json`.
- Notes: `--package-lock-only` keeps `node_modules/` untouched in the common case; `--legacy-peer-deps` is mandatory. If `bun install` reports `incorrect peer dependency` or a split Tiptap family, diagnose before continuing (runbook Phase 4 step 1).

### Task 3: Align the Playwright CI pins

- Status: COMPLETED
- Depends On: 1
- Objective: `.github/workflows/ci.yml` caches and installs Playwright 1.64.1, matching `@playwright/test`.
- Steps:
  1. Change the cache key at `.github/workflows/ci.yml:165` to `playwright-chromium-1.64.1-${{ hashFiles('bun.lock') }}`.
  2. Change the install step at `.github/workflows/ci.yml:172` to `run: bunx playwright@1.64.1 install --with-deps chromium`.
  3. Keep both explanatory comments and all surrounding YAML unchanged.
- Validation:
  - `Select-String -Path .github/workflows/ci.yml -Pattern '1\.64\.0'` returns nothing (no-match exits 1 — that exit code is the PASS condition).
  - `Select-String -Path .github/workflows/ci.yml -Pattern 'playwright-chromium-1\.64\.1','playwright@1\.64\.1'` returns exactly two matches.
  - `actionlint .github/workflows/ci.yml` exits 0.
- Notes: Affected file: `.github/workflows/ci.yml` only. This is file 4 of the npm change set (runbook gotcha: bump both pins in the same change set).

### Task 4: Verify lockfile contents and Flatpak integrity

- Status: COMPLETED
- Depends On: 2
- Objective: Both lockfiles resolve every bumped package as expected, and `package-lock.json` keeps complete integrity metadata.
- Steps:
  1. Print the resolved versions from `package-lock.json` for the nine `@tiptap/*` packages, `@testing-library/user-event`, `@playwright/test`, and `undici`:
     ```bash
     node -e "const l=require('./package-lock.json'); ['@tiptap/core','@tiptap/extension-color','@tiptap/extension-highlight','@tiptap/extension-image','@tiptap/extension-placeholder','@tiptap/extension-text-align','@tiptap/extension-text-style','@tiptap/pm','@tiptap/starter-kit','@testing-library/user-event','@playwright/test','undici'].forEach(p=>console.log(p, l.packages['node_modules/'+p]?.version))"
     ```
  2. Assert: all nine `@tiptap/*` are exactly `3.32.0`; `@testing-library/user-event` is `14.6.8`; `@playwright/test` is `1.64.1`; `undici` is `>= 8.12.1` (8.12.3 expected).
  3. Grep `bun.lock` for the same resolutions, for example `Select-String -Path bun.lock -Pattern '"@tiptap/core@3.32.0"','"@testing-library/user-event@14.6.8"','"@playwright/test@1.64.1"' -SimpleMatch` (one match per pattern; bun's `undici` entry may be `8.12.3`).
  4. Confirm the root `"version"` in `package-lock.json` is `0.7.5`, matching `package.json`.
  5. Run the completeness check:
     ```bash
     node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(nm.length+' entries, '+c.length+' with resolved+integrity')"
     ```
- Validation: step 2 assertions hold; step 3 finds the expected entries in `bun.lock`; the two counts in step 5 are equal. If any entry lacks `resolved`/`integrity`, delete `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then `cmd.exe /c bun install`, and repeat.
- Notes: The completeness check protects the Flatpak `npm ci --offline` build, not the local test run.

### Task 5: Run the JS validation suite

- Status: COMPLETED
- Depends On: 2
- Objective: The frontend type-checks, lints, and passes its unit tests with the new dependency set.
- Steps:
  1. Run `cmd.exe /c bun run type-check`.
  2. Run `cmd.exe /c bun run lint`.
  3. Run `cmd.exe /c bun run test:run`.
- Validation: all three commands exit 0. Record the Vitest file/test counts.
- Notes: Failure in `test:run` is the abort condition for the `@testing-library/user-event` and Tiptap bumps; diagnose before changing anything.

### Task 6: Run the Playwright print-layout suite

- Status: COMPLETED
- Depends On: 2, 3
- Objective: The print-layout suite passes on `@playwright/test` 1.64.1, proving the CI "Print layout tests" step will pass with the new pin.
- Steps:
  1. Run `cmd.exe /c bun run test:print`.
  2. If it fails because the chromium revision for 1.64.1 is not in the local cache, run `cmd.exe /c bunx playwright@1.64.1 install chromium`, then repeat step 1.
  3. If the browser cannot be installed (no network), record the limitation in the Decision Log and leave this task's print-layout proof to CI; do not skip the CI pin change.
- Validation: command exits 0 and reports every print test passing.
- Notes: Mirrors `.github/workflows/ci.yml:218-219`.

### Task 7: Apply the Cargo lockfile bumps and validate

- Status: COMPLETED
- Depends On: none
- Objective: `Cargo.lock` carries the PR #352 crate bumps without touching any manifest, and the workspace builds and tests cleanly.
- Steps:
  1. From the repo root, run `cargo update -p tauri --precise 2.12.4`.
  2. Run `cargo update -p sha2@0.11.0 --precise 0.11.1`.
  3. Inspect `git diff Cargo.lock` for the expected versions and for any `windows-*` / `webview2-com` package version change.
  4. Run `cargo test --workspace`.
  5. Run `cargo build -p mini-diarium --features custom-protocol`.
- Validation:
  - Both update commands exit 0.
  - `Select-String -Path Cargo.lock -Pattern 'version = "2.12.4"' -Context 1,0` shows the `tauri` package; `Select-String -Path Cargo.lock -Pattern 'name = "sha2"' -Context 0,1` shows 0.11.1; `tauri-runtime` is 2.12.2 and `tauri-runtime-wry` is 2.12.3 (or newer companions if cargo resolves them).
  - `git diff --stat` shows only `Cargo.lock`.
  - No `windows-*` or `webview2-com` package gains or changes a version; only dependency-edge lines may move from `windows-sys 0.60.2` to `0.61.2`.
  - `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` exit 0.
- Notes: PR #352 touches `Cargo.lock` only, so this is the runbook's Lockfile-Only Procedure. If a non-additive `windows-*` / `webview2-com` change appears, stop and surface it (Hard constraint 6). Record any divergence in the Decision Log.

### Task 8: Run the local E2E suite

- Status: COMPLETED
- Depends On: 5, 6, 7
- Objective: The full WebdriverIO suite passes against a release binary built from the updated workspace.
- Steps:
  1. Run `cmd.exe /c bun run test:e2e:local` (builds the release binary via `bun run tauri build`, then runs the clean-mode suite; expect several minutes).
  2. If the run fails, diagnose whether the failure is dependency-related before changing any test. Record the finding in the Decision Log.
- Validation: command exits 0; the script prints `✔ E2E tests passed`; the wdio summary reports 0 failing tests.
- Notes: The repo E2E rule says a dependency-update scope runs the local lane (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`). Windows/WebView2 lane.

### Task 9: Add the CHANGELOG entry and create scoped commits

- Status: COMPLETED
- Depends On: 8
- Objective: The batch is recorded under `## [0.7.6] - Unreleased` and the work is split into scoped commits that exclude user work.
- Steps:
  1. Add one `### Internal` bullet in `CHANGELOG.md` under `## [0.7.6] - Unreleased` (after the existing #345-#350 bullet), naming Dependabot #351, #352, and #353 and summarizing the npm, Playwright CI pin, and Cargo bumps. Follow `docs/best-practices/WRITING_STYLE.md` (no em dashes as connectors).
  2. Confirm `git config user.name` / `user.email`; export `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` for the commits.
  3. Commit 1, npm: `git commit -m "Dependency Update: bump npm and bun dependencies (#351, #353)" -m "Regenerates both lockfiles. Moves the CI Playwright cache key and install pin to 1.64.1. nix/package.nix npmDepsHash refresh omitted (Linux+Nix only); the Nix CI workflow prints the new hash after push." -- package.json bun.lock package-lock.json .github/workflows/ci.yml`.
  4. Commit 2, cargo: `git commit -m "Dependency Update: bump Cargo.lock dependencies (#352)" -m "tauri 2.12.4 and sha2 0.11.1, with their Tauri companion patches. No manifest change." -- Cargo.lock`.
  5. Commit 3, changelog: `git commit -m "docs(changelog): record dependency updates #351-#353" -- CHANGELOG.md`.
  6. Do not stage `docs/pr-344-analysis.md` or the plan file.
- Validation: `git log --oneline -3` shows the three commits; `git show --stat --format=%s HEAD~2..HEAD` shows exactly 4 files, 1 file, and 1 file; `git status --porcelain` lists only `docs/pr-344-analysis.md`.
- Notes: The pre-commit hook formats staged `src/**` and `src-tauri/**` files only; none of this change set matches those globs, so it is a no-op.

### Task 10: Cleanup and final verification

- Status: COMPLETED
- Depends On: 9
- Objective: No temporary artifacts remain and the whole change set passes the pre-flight checks.
- Steps:
  1. Remove the temporary PR diff files (`$env:TEMP\pr351.diff`, `$env:TEMP\pr352.diff`, `$env:TEMP\pr353.diff`).
  2. Inspect `git status --short`; confirm the only entries are the pre-existing untracked files and that the plan file stays invisible (locally excluded). Remove any scratch file this run created.
  3. Run every item in `## Pre-flight Checks`.
  4. Set this plan's `Plan Status` to `COMPLETED` and refresh `## Plan Self-Check` with the final `check-plan.py` output.
- Validation: `git diff --stat` is empty; `git status --porcelain` shows only `docs/pr-344-analysis.md`; every pre-flight command exits 0.
- Notes: Do not delete `docs/pr-344-analysis.md` or the plan file. Do not archive the plan unless the user asks.

## Project Gates

- **Post-task checklist, dependency-update scope**: full test suite + type-check + lint are mandatory (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:20`).
- **E2E rule**: a dependency-update scope runs `cmd.exe /c bun run test:e2e:local` locally (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`); Task 8 satisfies it.
- **Command wrappers**: project commands run via `cmd.exe /c ...`; `cargo` runs bare from the repo root. Backend tests must use `--workspace`.
- **Commit contract**: `Dependency Update: <short-summary>` for dependency commits; user identity (no LLM author, no co-author); no push (`procedures/npm.md` Phase 4 step 6).
- **Commit scoping**: one logical change per commit; always commit with explicit pathspecs (Hard constraint 4).
- **CHANGELOG**: required; `### Internal` entry under the unreleased `0.7.6` block (`CHANGELOG.md:37-46`).
- **Dual lockfiles**: `bun.lock` and `package-lock.json` are committed in the same change set (root `CLAUDE.md`).
- **npmDepsHash**: deferred until after the user pushes (Windows host; runbook Phase 5).
- **Formatting hooks**: `.githooks/pre-commit` formats staged `src/**` and `src-tauri/**` files only, so it is a no-op here; do not bypass it.
- **Coverage/CRAP gates**: unaffected (no source lines change).
- **TODO bookkeeping**: no TODO item covers this batch; `n/a`.

## Pre-flight Checks

Run before the plan may reach `COMPLETED`. This is a named checklist of this project's actual
commands, distinct from per-task validation: per-task validation proves one task worked, these
prove the repository as a whole is in a shippable state.

- [x] `cmd.exe /c bun run type-check` (exit 0, no diagnostics)
- [x] `cmd.exe /c bun run lint` (0 errors, 7 pre-existing complexity warnings)
- [x] `cmd.exe /c bun run test:run` (117 files, 1310 tests)
- [x] `cmd.exe /c bun run test:print` (1 passed, 1.8 s)
- [x] `cmd.exe /c bun run build` (vite 8.3.4, built in 8.02 s)
- [x] `cargo test --workspace` (593 app tests + 42 crypto tests, 0 failed)
- [x] `cargo build -p mini-diarium --features custom-protocol` (exit 0)
- [x] `actionlint .github/workflows/ci.yml` (exit 0)
- [x] `cmd.exe /c bun run test:e2e:local` (6/6 spec files, 12 tests)
- [x] `git status --porcelain` shows only `docs/pr-344-analysis.md`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what the plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

_No entries yet — the section is append-only._

### DEC-001 — Cargo update validated by lockfile inspection, not by `$LASTEXITCODE`

- Date: 2026-10-22
- Task: 7
- Decision: The first `cargo update -p tauri --precise 2.12.4` ran with PowerShell `2>&1` redirection, which turned cargo's stderr progress lines into `NativeCommandError` records and made the shell report a non-zero status. The update itself succeeded (`tauri` 2.12.3→2.12.4, `tauri-runtime` 2.12.1→2.12.2, `tauri-runtime-wry` 2.12.1→2.12.3). Completion was confirmed by `git diff Cargo.lock`, a clean `cargo test --workspace`, and a clean `cargo build -p mini-diarium --features custom-protocol` instead of re-reading the redirected exit code.
- Rationale: Cargo writes progress to stderr, so a 2>&1 capture is not a reliable exit-code signal in this shell. The lockfile diff and the downstream build are deterministic proofs that the update applied.

## Final Verification

The end-to-end check is Task 10 with the full `## Pre-flight Checks` list. The decisive signals are:
both lockfiles list the nine `@tiptap/*` packages at 3.32.0 plus user-event 14.6.8, Playwright
1.64.1, and undici 8.12.x; `.github/workflows/ci.yml` caches and installs Playwright 1.64.1;
`Cargo.lock` lists `tauri` 2.12.4 and `sha2` 0.11.1 with no `windows-*` package version change;
the unit, print-layout, Rust, and E2E suites pass; and the only untracked file left is the user's
`docs/pr-344-analysis.md`.

## Approval Gate

Approved by the user on 2026-10-22.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" "docs/plans/2026-10-22-apply-dependabot-dependency-prs-351-353-plan.md" --dir docs/plans
0 error(s), 0 warning(s)
```

Run: 2026-10-22

## Execution Notes

- Update task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
