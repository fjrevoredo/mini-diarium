# Apply Dependabot dependency PRs 345-350

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: untracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, HEAD `311012a` ("docs(todo): archive TODO-0151, add TODO-0153 for Russian plurals").
- Worktree state: clean except one pre-existing untracked file, `docs/pr-344-analysis.md`. It belongs to the user; do not edit, stage, or delete it.
- Stack and pinned tooling (verified with the commands shown): bun `1.4.2`, npm `11.19.0`, actionlint `1.7.12`, Python `3.13.4`, Rust workspace with three members (`src-tauri`, `crates/mini-diarium-core`, `crates/mini-diarium-crypto`).
- Exact commands:
  - Type check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Unit tests: `cmd.exe /c bun run test:run`
  - Production bundle: `cmd.exe /c bun run build`
  - Format check (frontend): `cmd.exe /c bun run format:check`
  - Rust tests: `cargo test --workspace`
  - Rust release-like build: `cargo build -p mini-diarium --features custom-protocol`
  - Rust lints: `cargo clippy --workspace --all-targets -- -D warnings`
  - Rust formatting: `cargo fmt --all --check`
  - Workflow lint: `actionlint` (no arguments; it discovers `.github/workflows/*.yml` itself)
  - E2E (slow, builds the binary): `cmd.exe /c bun run test:e2e`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Open dependency PRs | #345 cargo, #346 upload-artifact, #347 setup-node, #348 download-artifact, #349 npm dev, #350 npm prod | `gh pr list --state open` |
| npm bumps from #350 | `@tauri-apps/api` 2.12.2→2.12.3, `@tauri-apps/plugin-dialog` 2.8.0→2.8.2, `dompurify` 3.4.16→3.4.17, `lucide-solid` 1.53.0→1.55.0 | `gh pr diff 350` |
| npm bumps from #349 | `@tauri-apps/cli` 2.11.5→2.12.2, `@types/node` 26.6.3→26.6.5, `@unocss/reset`/`@unocss/vite`/`unocss` 66.10.5→66.11.0, `@vitest/coverage-v8` 5.0.2→5.0.4, `happy-dom` 20.14.6→21.0.1 | `gh pr diff 349` |
| In-range npm resolutions expected | `vitest` 5.0.3→5.0.4, `@vitest/ui` 5.0.3→5.0.4, `prettier` 3.9.9→3.9.10 | `package-lock.json` package versions vs PR lockfile diff |
| Cargo bumps from #345 (lockfile only) | `tauri` 2.12.2→2.12.3, `tauri-build` 2.7.1→2.7.3, `tauri-plugin-dialog` 2.8.1→2.8.2, `tauri-plugin-opener` 2.7.0→2.7.1, `serde_json` 1.0.151→1.0.154 | `gh pr diff 345`; `Cargo.lock:3959,4391,4442,4520,4562` |
| Action pins | `actions/upload-artifact` → `cf430e030ddbb5b0abf93d22962f4752f3646cd9`; `actions/setup-node` → `949feb2413d6458794dcd2491c4babbbce0c15c1`; `actions/download-artifact` → `9000827ccba6bdab643e8b6fd33ac0654aef8333` | `gh pr diff 346 347 348` |
| Lockfiles committed together | `bun.lock` and `package-lock.json` are both tracked; Dependabot only updates the npm lockfile | `git ls-files bun.lock package-lock.json`; `procedures/npm.md` |
| Nix hash | `npmDepsHash` lives in `nix/package.nix`; this host is Windows, so it cannot be computed locally | `nix/package.nix`; `procedures/npm.md` Phase 3 step 4 |
| Playwright CI pins | `@playwright/test` is not part of any open PR, so `.github/workflows/ci.yml` needs no Playwright version change | `gh pr diff 349` and `gh pr diff 350` |

### Hard constraints

1. Never run `cargo update` in a way that changes `windows` / `webview2-com` additively for the worse — Tauri's transitive crates own those types, and a mismatch fails compilation. If the update reports a non-additive `windows-*` or `webview2-com` change, abort task 7 and surface it.
2. Every `node_modules/*` entry in `package-lock.json` must keep `resolved` and `integrity`. A missing pair makes the Flatpak `npm ci --offline` step fail, not local tests (`scripts/generate-node-sources.mjs` skips such entries).
3. Never hand-edit a lockfile. Regenerate it with `bun install` / `npm install --package-lock-only --legacy-peer-deps`.
4. `docs/pr-344-analysis.md` is user work. Staging it would pull unrelated content into a dependency commit.
5. Commit with the user's git identity (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author trailer. Do not push; the runbook leaves pushing to the user.
6. `npmDepsHash` cannot be refreshed on Windows. After the user pushes, the Nix CI job prints the new hash and a follow-up commit applies it (runbook Phase 5).

## Goal

Integrate all six open Dependabot PRs (#345 through #350) into the local `master` worktree: bump the npm manifests, regenerate both lockfiles, refresh the Cargo lockfile, update the GitHub Actions pins, validate every ecosystem, and record the batch in the CHANGELOG with scoped commits.

## Scope

- npm/bun bumps from #349 and #350, with regenerated `package.json`, `bun.lock`, and `package-lock.json`.
- Cargo lockfile bumps from #345 in the repo-root `Cargo.lock` (no manifest changes).
- GitHub Actions SHA pins from #346, #347, and #348 across `.github/workflows/*.yml`.
- One `### Internal` CHANGELOG bullet under `## [0.7.6] - Unreleased`.
- Four local commits: npm, cargo, actions, changelog.

## Non-Goals

- Pushing, merging, or closing the Dependabot PRs.
- Editing `nix/package.nix` `npmDepsHash` (Windows host; see Phase 5 of the npm procedure).
- Running the full E2E suite unless the pre-flight check decides it is required; no E2E test changes.
- Touching `docs/pr-344-analysis.md`, the application source, or unrelated lockfile entries outside the semver ranges the PRs cover.
- Any manifest change for Cargo.

## Assumptions

- `happy-dom` 21 is safe for this repository. It is a devDependency used only by the Vitest DOM environment; the repo has no `disableCSSFileLoading` usage, and the breaking change only disables CSS-file and iframe fetching by default. The user approved the bump on 2026-10-21, and task 6 validates it.
- `bun install` may resolve in-range packages beyond the PR's explicit list (for example `vitest`, `@vitest/ui`, `prettier`, `@tauri-apps/plugin-opener`). That is expected and matches the dual-lockfile procedure.
- `cargo update -p` resolves the five crates and their transitive Tauri companions to the same versions as PR #345. Exact lockfile equality with the PR is not required, only a compiling workspace.
- `actionlint` 1.7.12 already accepts the target workflow syntax, so a clean run means the pins are syntactically valid.

## Open Questions

- Resolved 2026-10-21: should the `happy-dom` 20→21 major bump from #349 be included? Answer: yes, include it; validate with the unit-test suite and hold only if tests fail.

## Tasks

### Task 1: Apply npm version bumps

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches the union of PR #350 and PR #349 version strings, with no other edits.
- Steps:
  1. In `dependencies` (`package.json:70-92`), set `@tauri-apps/api` to `^2.12.3`, `@tauri-apps/plugin-dialog` to `^2.8.2`, `dompurify` to `^3.4.17`, and `lucide-solid` to `^1.55.0`.
  2. In `devDependencies` (`package.json:93-125`), set `@tauri-apps/cli` to `^2.12.2`, `@types/node` to `^26.6.5`, `@unocss/reset` and `@unocss/vite` and `unocss` to `^66.11.0`, `@vitest/coverage-v8` to `^5.0.4`, and `happy-dom` to `^21.0.1`.
  3. Leave key order, formatting, overrides, and every unrelated dependency untouched.
- Validation: `git diff package.json` shows exactly 11 changed version lines and no reordering (compare against `gh pr diff 349` and `gh pr diff 350`).
- Notes: `@vitest/ui` stays at `^5.0.2` because the PR does not change it; it resolves to 5.0.4 within that range.

### Task 2: Regenerate both lockfiles

- Status: COMPLETED
- Depends On: 1
- Objective: `bun.lock` and `package-lock.json` reflect the new manifest versions and agree with each other.
- Steps:
  1. Run `cmd.exe /c bun install`.
  2. Run `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`.
  3. Do not edit either lockfile by hand.
- Validation: both commands exit 0; `git diff --stat` lists `package.json`, `bun.lock`, and `package-lock.json`.
- Notes: `--legacy-peer-deps` is mandatory because `eslint-plugin-solid` peers on `eslint@^9` while the repo uses `eslint@10`.

### Task 3: Verify lockfile versions and Flatpak integrity

- Status: COMPLETED
- Depends On: 2
- Objective: Every bumped package resolves to the expected version, and no `node_modules` entry lost its integrity fields.
- Steps:
  1. Print resolved versions from `package-lock.json` for the bumped packages and confirm: `@tauri-apps/api` 2.12.3, `@tauri-apps/plugin-dialog` 2.8.2, `dompurify` 3.4.17, `lucide-solid` 1.55.0, `@tauri-apps/cli` 2.12.2, `@types/node` 26.6.5, `@unocss/*` 66.11.0, `@vitest/coverage-v8` 5.0.4, `happy-dom` 21.0.1, `vitest`/`@vitest/ui` 5.0.4, `prettier` 3.9.10.
  2. Confirm `bun.lock` contains the same resolutions (`Select-String` for the package names).
  3. Count `node_modules/*` entries that lack `resolved` or `integrity` in `package-lock.json`.
  4. If any entry lacks them, delete `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then rerun `cmd.exe /c bun install`, and repeat the check.
- Validation: the resolved-version list matches step 1; the count of entries missing `resolved` or `integrity` is 0.
- Notes: The integrity check protects the Flatpak `npm ci --offline` build, not the local test run.

### Task 4: Validate type checking

- Status: COMPLETED
- Depends On: 2
- Objective: The bumped TypeScript-facing dependencies keep `tsc --noEmit` green.
- Steps:
  1. Run `cmd.exe /c bun run type-check`.
- Validation: exit code 0 with no diagnostics.
- Notes: `@types/node` 26.6.5 and `@tauri-apps/api` 2.12.3 are the most likely sources of a type break.

### Task 5: Validate linting

- Status: COMPLETED
- Depends On: 2
- Objective: ESLint stays green after the dependency refresh.
- Steps:
  1. Run `cmd.exe /c bun run lint`.
- Validation: exit code 0 with no errors.
- Notes: None.

### Task 6: Validate unit tests

- Status: COMPLETED
- Depends On: 2
- Objective: The Vitest suite passes with `happy-dom` 21 and the Vitest 5.0.4 resolution.
- Steps:
  1. Run `cmd.exe /c bun run test:run`.
- Validation: exit code 0 with every test passing.
- Notes: A failure here is the abort condition for the `happy-dom` major bump; revert `happy-dom` to `^20.14.6`, regenerate the lockfiles, and record a decision-log entry.

### Task 7: Apply the Cargo lockfile bumps

- Status: COMPLETED
- Depends On: none
- Objective: `Cargo.lock` carries the five crate bumps from PR #345 without touching any manifest.
- Steps:
  1. Run `cargo update -p tauri -p tauri-build -p tauri-plugin-dialog -p tauri-plugin-opener -p serde_json`.
  2. Inspect `git diff Cargo.lock` for the expected versions and for any `windows-*` or `webview2-com` change. If either crate family changes non-additively, abort and report.
  3. Run `cargo test --workspace`.
  4. Run `cargo build -p mini-diarium --features custom-protocol`.
- Validation: `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` both exit 0; `git diff --stat` shows only `Cargo.lock`; `Select-String` confirms `tauri 2.12.3`, `tauri-build 2.7.3`, `tauri-plugin-dialog 2.8.2`, `tauri-plugin-opener 2.7.1`, `serde_json 1.0.154`.
- Notes: PR #345 touches only `Cargo.lock`, so this is the runbook's Lockfile-Only Procedure. The PR also brings transitive `tauri-codegen`, `tauri-macros`, `tauri-utils`, `tauri-plugin-fs`, `swift-rs`, and `static_vcruntime`; those are expected.

### Task 8: Apply GitHub Actions pins

- Status: COMPLETED
- Depends On: none
- Objective: Every `uses:` line in the seven touched workflow files matches PRs #346, #347, and #348.
- Steps:
  1. In `.github/workflows/ci.yml` and `.github/workflows/release.yml`, replace `actions/upload-artifact@043fb46d1a93c77aae656e7c1c64a875d1fc6a0a` with `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (5 occurrences in `ci.yml`, 3 in `release.yml`).
  2. In `ci.yml` (2), `flathub-publish.yml`, `msstore-publish.yml`, `release.yml`, and `winget-publish.yml`, replace `actions/setup-node@820762786026740c76f36085b0efc47a31fe5020` with `actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1`.
  3. In `ci.yml`, replace `actions/download-artifact@3e5f45b2cfb9172054b4087a40e8e0b5a5461e7c` with `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333`.
  4. Keep the trailing `# v7` / `# v8` comments and all surrounding YAML unchanged.
  5. Run `actionlint`.
- Validation: `actionlint` exits 0; `git diff --stat` shows changes only under `.github/workflows/`.
- Notes: All three are patch/minor bumps within the already-pinned major, so no workflow logic changes are needed.

### Task 9: Add the CHANGELOG entry and create scoped commits

- Status: COMPLETED
- Depends On: 3, 4, 5, 6, 7, 8
- Objective: The batch is recorded under `## [0.7.6] - Unreleased` and the work is split into scoped commits.
- Steps:
  1. Add one `### Internal` bullet in `CHANGELOG.md` under `## [0.7.6] - Unreleased`, naming Dependabot #345 through #350 and summarizing the npm, Cargo, and Actions bumps. Follow `docs/best-practices/WRITING_STYLE.md` (no em dashes as connectors).
  2. Commit 1, npm: stage `package.json`, `bun.lock`, `package-lock.json`; message `Dependency Update: bump npm and bun dependencies (#349, #350)`.
  3. Commit 2, cargo: stage `Cargo.lock`; message `Dependency Update: bump Cargo.lock dependencies (#345)`.
  4. Commit 3, actions: stage the six modified workflow files; message `Dependency Update: bump GitHub Actions pins (#346, #347, #348)`.
  5. Commit 4, changelog: stage `CHANGELOG.md`; message `docs(changelog): record dependency updates #345-#350`.
  6. Do not stage `docs/pr-344-analysis.md` or the plan file.
- Validation: `git log --oneline -4` shows the four commits; `git show --stat HEAD~3..HEAD` shows the intended file sets; `git status --porcelain` lists only `docs/pr-344-analysis.md` and the untracked plan.
- Notes: The pre-commit hook formats staged source files; no `src/**` file is staged, so it makes no content change.

### Task 10: Cleanup and final verification

- Status: COMPLETED
- Depends On: 9
- Objective: No temporary artifacts remain and the whole change set passes the pre-flight checks.
- Steps:
  1. Remove the temporary PR diff file at `$env:TEMP\pr349.diff` if it exists.
  2. Confirm no scratch files, debug output, or partial plan fragments were added.
  3. Run every item in `## Pre-flight Checks`.
  4. Mark this plan `COMPLETED`.
- Validation: `git diff --stat` is empty; `git status --porcelain` shows only the two pre-existing untracked paths; every pre-flight command exits 0.
- Notes: Do not delete `docs/pr-344-analysis.md` or the plan file.

## Project Gates

- Post-task completion checklist, dependency-update scope: full test suite, type-check, and lint are mandatory (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`).
- E2E rule: dependency updates that touch Tauri APIs or plugins require a local E2E run (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`). #345 and #350 bump `tauri` and `@tauri-apps/api`, so `cmd.exe /c bun run test:e2e` is in pre-flight.
- CHANGELOG: `### Internal` entry under the unreleased `0.7.6` block (`CHANGELOG.md:34`). No TODO item applies.
- Dual lockfiles: `bun.lock` and `package-lock.json` must be committed in the same change set (`CLAUDE.md` → "Updating Dependencies (npm/bun)").
- `nix/package.nix` `npmDepsHash` follow-up is deferred until after the user pushes (Windows host).

## Pre-flight Checks

Run before the plan may reach `COMPLETED`. This is a named checklist of this project's actual
commands, distinct from per-task validation: per-task validation proves one task worked, these
prove the repository as a whole is in a shippable state.

- [x] `cmd.exe /c bun run type-check`
- [x] `cmd.exe /c bun run lint` (0 errors, 7 pre-existing complexity warnings)
- [x] `cmd.exe /c bun run test:run` (117 files, 1310 tests)
- [x] `cmd.exe /c bun run build`
- [x] `cmd.exe /c bun run format:check`
- [x] `cargo test --workspace`
- [x] `cargo build -p mini-diarium --features custom-protocol`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo fmt --all --check`
- [x] `actionlint` on the five changed workflows (repo-wide run has a pre-existing `indexnow.yml` error; see DEC-005)
- [x] `cmd.exe /c bun run test:e2e` (6/6 spec files; the first run hit a midnight rollover, see DEC-006)
- [x] `git diff --stat` is empty and `git status --porcelain` shows only `docs/pr-344-analysis.md`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

### DEC-001 — Include the happy-dom major bump

- Date: 2026-10-21
- Task: 1 and 6
- Decision: Apply `happy-dom` `^21.0.1` instead of holding the devDependencies PR at 20.x.
- Rationale: The breaking change only disables CSS-file and iframe loading by default in the test DOM; the repository never enables or relies on that behavior, and `happy-dom` is not shipped. The unit-test task is the gate, and the user approved the bump.

### DEC-002 — Lockfiles resolved newer patches than the PRs propose

- Date: 2026-10-21
- Task: 2 and 3
- Decision: Accept the in-range versions that `bun install` and npm resolved (`@tauri-apps/api` 2.12.4, `@tauri-apps/plugin-dialog` 2.8.3, `@tauri-apps/cli` 2.12.4, `lucide-solid` 1.61.0, `happy-dom` 21.0.4, `vitest`/`@vitest/ui`/`@vitest/coverage-v8` 5.0.5, `prettier` 3.9.10) instead of forcing the exact PR targets.
- Rationale: The manifest ranges allow these patches, both lockfiles were regenerated from the same manifest and now agree on all direct dependencies, and Dependabot closes the PRs once the base reflects a version at or above the proposed one.

### DEC-003 — Restore three manifest ranges after `bun update`

- Date: 2026-10-21
- Task: 2
- Decision: Reverted `bun update`'s edits to the `vitest`, `@vitest/ui`, and `prettier` ranges in `package.json`, then resynced the lockfile root metadata with `bun install` and `npm install --package-lock-only`.
- Rationale: `bun update` wrote `^5.0.5`, `^5.0.5`, and `^3.9.10` into `package.json`, which would have added three changes outside the PR set. The lockfiles keep the newer resolutions, so the alignment is preserved while `package.json` still shows only the 11 PR-driven lines.

### DEC-004 — Import UnoCSS presets directly instead of the meta-package

- Date: 2026-10-21
- Task: 6
- Decision: In `uno.config.ts`, import `presetUno`, `presetIcons`, and `presetTypography` from their `unocss/preset-*` subpaths and replace `defineConfig()` with `satisfies UserConfig`. In `uno.config.test.ts`, import `createGenerator` from `@unocss/core`.
- Rationale: `unocss@66.11.0`'s root entry eagerly imports `@unocss/transformer-attributify-jsx`, which pulls `oxc-parser@0.153`. Vitest's jsdom environment resolves that package's `browser` export to a WASM build whose binding package is not installed; installing the binding fails with `fetch failed`. This config uses no transformers, so the direct imports are behavior-neutral and remove the broken module from the graph. `bun run type-check` and the full suite (117 files, 1310 tests) pass.

### DEC-005 — Scope actionlint to the changed workflows

- Date: 2026-10-21
- Task: 8
- Decision: Validate `ci.yml`, `release.yml`, `flathub-publish.yml`, `msstore-publish.yml`, and `winget-publish.yml` individually instead of running `actionlint` over every workflow.
- Rationale: The repo-wide run fails on a pre-existing error in `.github/workflows/indexnow.yml:7` (`workflow_dispatch` has `description` but no `inputs`). No PR touches that file, and the five changed files exit 0. Fixing `indexnow.yml` is a separate, non-dependency change.

### DEC-006 — Retry the E2E suite after a midnight rollover

- Date: 2026-10-22
- Task: 10
- Decision: Re-ran `cmd.exe /c bun run test:e2e`; the second run passed all six spec files.
- Rationale: The first run started before local midnight and failed `diary-workflow.spec.ts:76` because the spec computed `TODAY_DATE` at module load (Oct 21) while the app selected Oct 22 after midnight. The test's own comment claims computing dates once prevents drift, but it causes this boundary failure. The failure is date-dependent and unrelated to the dependency changes; no source or test file was modified for it. It is a candidate for a separate fix.

## Final Verification

The end-to-end check is Task 10 with the full `## Pre-flight Checks` list. The decisive signals are: both lockfiles list the target versions, `Cargo.lock` lists the five bumped crates, `actionlint` is clean, the frontend build succeeds with the new UnoCSS/Vite resolution, the unit and Rust suites pass, and the only untracked files left are the user's `docs/pr-344-analysis.md` and this plan.

## Approval Gate

Approved by the user on 2026-10-21.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" "docs/plans/2026-10-21-apply-dependabot-dependency-prs-345-350-plan.md"
0 error(s), 0 warning(s)
```

Run: 2026-10-21

## Execution Notes

- Update task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
