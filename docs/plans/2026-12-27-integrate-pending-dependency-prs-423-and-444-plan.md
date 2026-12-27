# Integrate pending dependency PRs 423 and 444

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
- Template: simple
- Tracking: tracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-27 04:41 UTC
- State: Plan COMPLETED; both dependency PRs integrated locally with all local gates passing; commits b778b886, 9f88905c, 133d3081, plus plan commit; no push.
- Green / Red: frozen install, type-check, lint, format, Vitest 145 files/1834 tests, Windows E2E 13/13, Cargo tests 490+926+58, clippy, rustfmt, custom-protocol build, locked metadata all pass
- Next runnable: none
- Live environment: clean tracked worktree; unrelated untracked docs/explorations/2026-12-27-fenmark-repository-review.md left untouched; scratch worktree and temp probe dirs removed
- Next IDs: none
- Risks: hosted CI, Nix, Flatpak, and remote E2E pending after push; PRs #423 and #444 remain open
- Stop: done — Nothing remains in this plan; hosted CI and PR updates wait for the user to push.

## Context For A Clean Session

- Repository: `D:/Repos/mini-diarium`, branch `master`, clean at `d65334b5` before this plan file (`git status --short --branch`, `git rev-parse HEAD`). During plan review an unrelated untracked `docs/explorations/2026-12-27-fenmark-repository-review.md` appeared (user or other-agent work; never stage, edit, or delete it). Shell is PowerShell on Windows 11; run project commands as written from the repo root (root `AGENTS.md` "Windows shells").
- Stack and versions: Cargo 1.95.0 workspace with members `src-tauri`, `crates/mini-diarium-core`, `crates/mini-diarium-crypto`; Bun 1.3.14, Node v26.14.0, npm 11.21.3; Tauri `2.13.1` (`Cargo.lock:4207-4208`), `windows` `0.62.2` (`Cargo.lock:5238-5239`), `webview2-com` `0.39.1` (`Cargo.lock:5151-5152`); project version `0.11.0` (`package.json:3`, `package-lock.json:3`). WSL Ubuntu exists and has `curl`/`x86_64` and the repo at `/mnt/d/Repos/mini-diarium` for the Nix hash.
- Exact commands:
  - Lockfiles: `bun install`; `npm install --package-lock-only --legacy-peer-deps`
  - Frontend checks: `bun run type-check`; `bun run lint`; `bun run format:check`; `bun run test:run`
  - E2E: `bun run test:e2e:local`
  - Backend checks: `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all --check`; `cargo build -p mini-diarium --features custom-protocol`; `cargo metadata --locked --format-version 1`
  - Nix hash (inside WSL, per `docs/NIX_WINDOWS_WSL.md`): `task_nix_dir=$(mktemp -d /tmp/fenmark-nix-XXXXXXXX)`, download `nix-portable` v012 x86_64, `NP_LOCATION="$task_nix_dir/state"`, `NP_RUNTIME=proot`, then `"$task_nix_dir/nix-portable" nix run --extra-experimental-features 'nix-command flakes' --option sandbox false nixpkgs#prefetch-npm-deps -- package-lock.json`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Open dependency PRs | #444 npm dev `es-toolkit` `1.47.1`→`1.54.0` (branch `dependabot/npm_and_yarn/es-toolkit-1.54.0`, files `package-lock.json` only, labels `dependencies`/`javascript`); #423 cargo `windows-sys` `0.61.2`→`0.101.0` (branch `dependabot/cargo/windows-sys-0.101.0`, files `Cargo.lock`, `crates/mini-diarium-core/Cargo.toml`, `src-tauri/Cargo.toml`, labels `dependencies`/`rust`) | `gh pr list --state open --json number,title,labels,headRefName`; `gh pr view 444 --json files`; `gh pr view 423 --json files` |
| #444 dependency shape | `es-toolkit` is transitive dev tooling only: no `package.json` dependency entry; `mermaid` override `11.16.1` (`package.json:79`) requires `es-toolkit ^1.45.1` (`package-lock.json:10649`); `@mermaid-js/mermaid-cli` `12.2.0` (`package.json:112`) is a devDependency; current lockfiles resolve `1.47.1` (`package-lock.json:8256-8259`, `bun.lock:1147`) | `Select-String -Path package.json,package-lock.json,bun.lock -Pattern 'es-toolkit'`; grep of `src/` and `scripts/` found no direct import |
| #444 PR lockfile is not directly applicable | PR base is older master `78936689`; its `package-lock.json` diff includes unrelated churn (nested `@napi-rs/canvas`, `puppeteer`, `playwright-core`, etc.) and the CI Nix failure hash `sha256-MXuyoEjtV7jbRe//Pbwo6rEi0MbVqxZ4vJq2C2YmEcI=` was computed on that old lockfile | `git merge-base HEAD origin/dependabot/npm_and_yarn/es-toolkit-1.54.0`; `gh run view 51206263144 --log-failed`; `git diff 78936689 origin/dependabot/npm_and_yarn/es-toolkit-1.54.0 -- package-lock.json` |
| Transitive bun update semantics | `bun update es-toolkit` adds `es-toolkit` to `package.json` dependencies and leaves nested `mermaid/es-toolkit@1.47.1`; restoring `package.json` then `bun install` reverts to `1.47.1`. Precedent for an override on a transitive bump is `cross-spawn` (`docs/archive/2026-12-02-integrate-dependency-pull-requests-plan.md` DEC-002; `package.json:72`). In a temp copy, adding `"es-toolkit": "^1.54.0"` to `overrides` and running `bun install --ignore-scripts` changed only the override list plus `es-toolkit` line in `bun.lock`, and `npm install --package-lock-only --legacy-peer-deps --ignore-scripts` changed only the `es-toolkit` block in `package-lock.json` | temp copies at `%TEMP%\dep-pr-test-*`; `git diff --no-index` |
| Lockfile health | `package-lock.json` root/package/`packages[""]` version all `0.11.0`; 977 `node_modules/*` entries, 977 with both `resolved` and `integrity`, no `node_modules/puppeteer`; current `npmDepsHash = "sha256-91Xv+O2ySPYQ3RzvO2N7HjiZ5qdUwztlKd+spccBygc="` at `nix/package.nix:70` | `node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(l.version,l.packages[''].version,nm.length,c.length,!!l.packages['node_modules/puppeteer'])"`; `Select-String -Path nix/package.nix -Pattern 'npmDepsHash'` |
| #423 manifest lines | Both change only `windows-sys = { version = "0.61"` to `version = "0.101"` while keeping features: `src-tauri/Cargo.toml:106` (`Win32_System_RemoteDesktop`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_Foundation`) and `crates/mini-diarium-core/Cargo.toml:66` (`Win32_Foundation`, `Win32_Security*`, `Win32_Storage_FileSystem`, `Win32_System_Threading`) | `gh pr diff 423`; `Get-Content` of both manifests |
| #423 fresh resolution | Scratch worktree at `D:/Repos/scratch/dep-pr-423-test` (`d65334b5`) with only both manifest lines changed: `cargo metadata --format-version 1` rewrote `Cargo.lock` `+30/-15`, adding `windows-sys 0.101.0` and `windows-link 0.101.0`, keeping `windows-sys 0.45.0`, `0.59.0`, `0.61.2` and `windows-link 0.2.1`, and only qualifying existing `windows-link` references to `windows-link 0.2.1`; `cargo update -p windows-sys` is ambiguous, and `cargo update -p windows-sys@0.61.2 --precise 0.101.0` fails because `rfd 0.18.0` (via `tauri-plugin-dialog 2.9.0`) requires `windows-sys ^0.61` | scratch worktree commands; `git -C D:/Repos/scratch/dep-pr-423-test diff Cargo.lock` |
| #423 Dependabot diff is not adopted | PR's old-base `Cargo.lock` diff downgraded `dirs-sys`, `errno`, `gio-sys`, `rustix`, `tempfile`, and `winapi-util` from `windows-sys 0.61.2` to `0.59.0`; fresh resolution above does not do that | `git diff 7c4290a origin/dependabot/cargo/windows-sys-0.101.0 -- Cargo.lock` |
| #423 CI evidence | `Build (windows-latest)` passed (Tauri app compiled with the new `windows-sys`), `Build (Linux)` passed; `Test (backend)` failed only the CRAP gate at `src-tauri/src/commands/destination.rs:74` `ensure_safe_destination` (`10.0025`→`10.0244`) on a base older than master commit `5805351b`, which moved the stream check into `names_a_stream()` | `gh pr checks 423`; `gh run view 51447803338 --json jobs`; `git show 5805351b -- src-tauri/src/commands/destination.rs` |
| #423 prior disposition | The 2026-12-21 plan rejected #423 (`docs/archive/2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md` DEC-001; `CHANGELOG.md:113`). The runbook reject rule names `windows`/`webview2-com`; `windows-sys` is not one of those, and the fresh resolution is additive under the `windows-*` guard | runbook `ENTRY.md` + `procedures/cargo.md`; scratch resolution above |
| Commit identity / convention | `git config user.name` = `Francisco J. Revoredo`; `git config user.email` = `fjrevoredo@gmail.com`; prior dependency commits use `Dependency Update: ...` messages with no co-author and no push (`git show 01387ef2 --no-patch`, `git show 628d6a74 --no-patch`) | `git config user.name`; `git config user.email`; `git log --oneline --grep='Dependency Update' -5` |
| Changelog shape | `CHANGELOG.md` has `## [Unreleased]` at line 37 with existing `### Security` (line 39), `### Fixed` (line 44), and `### Internal` (line 48) sections, ending before `## [0.11.0]` at line 52; prior dependency updates add one bullet under `### Internal` | `Select-String -Path CHANGELOG.md -Pattern '^## \[|^### '`; `Get-Content CHANGELOG.md` lines 37-51 |
| Plan convention | `docs/plans/` holds tracked plans; completed dependency plans are committed there and later archived under `docs/archive/` | `git ls-files docs/plans`; `git log --follow --oneline -- docs/archive/2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md` |
| Unrelated untracked file | `docs/explorations/2026-12-27-fenmark-repository-review.md` (15 KB, appeared 2026-12-27 05:14) is user or other-agent work, not part of this dependency task | `git status --porcelain=v1`; `Get-Item docs/explorations/2026-12-27-fenmark-repository-review.md` |

### Hard constraints

1. Keep `bun.lock`, `package-lock.json`, and `nix/package.nix` `npmDepsHash` synchronized with `package.json`; a stale `bun.lock` fails every CI job at `bun install --frozen-lockfile`, a stale `npmDepsHash` fails the Nix workflow, and missing `resolved`/`integrity` entries fail the Flatpak `npm ci --offline` build (`procedures/npm.md` Gotchas).
2. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock`; regenerate with package managers, because manual edits cause frozen-lockfile and integrity failures (`procedures/npm.md` Phase 3 step 5; `procedures/cargo.md` Gotchas).
3. For #423, abort if `Cargo.lock` changes an existing `windows-*` or `webview2-com` crate version non-additively; such a change is tied to Tauri's transitive crates and can cause type incompatibilities (`procedures/cargo.md` Gotchas). Adding a parallel `windows-sys 0.101.0`/`windows-link 0.101.0` pair while keeping all existing versions is acceptable.
4. Limit edits to the dependency files (`package.json` override line only, `bun.lock`, `package-lock.json`, `nix/package.nix`, `Cargo.lock`, both `Cargo.toml` version lines), `CHANGELOG.md`, and this plan; do not touch application source or unrelated manifest ranges, because the runbook scopes this task to dependency updates.
5. Commit with the user's git identity only (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author trailer, no push; do not close or comment on PRs without explicit user approval (`ENTRY.md` Scope Boundaries; prior dependency commits).
6. Run the local E2E lane; this dependency batch changes `#[cfg(windows)]` backend code via `windows-sys` and is a dependency-update scope, so the post-task checklist requires `bun run test:e2e:local` on this Windows host.
7. The `npmDepsHash` refresh is the only permitted deferral: if WSL `nix-portable` cannot compute it, record a Decision Log entry with the exact Phase 5 follow-up (after push: read the `npmDepsHash is stale. Set it to sha256-...` annotation from the failed Nix run, set `nix/package.nix`, commit `chore(nix): refresh npmDepsHash`, push, require Nix workflow to pass).
8. Leave the unrelated untracked `docs/explorations/2026-12-27-fenmark-repository-review.md` untouched and never stage it; staging or deleting another agent's work would corrupt user files and contaminate the dependency commits.

## Goal

Integrate open dependency PRs #444 (`es-toolkit` 1.54.0) and #423 (`windows-sys` 0.101.0) into local `master`: both npm lockfiles and `package-lock.json` stay healthy with a refreshed `npmDepsHash`, `Cargo.lock` takes only the additive `windows-sys`/`windows-link` 0.101 change, all local frontend, backend, formatting, lint, and E2E gates pass, `CHANGELOG.md` records the update, and scoped local commits exist without a push.

## Scope

- `package.json`: add `"es-toolkit": "^1.54.0"` to `overrides` (transitive-only dependency), regenerate `bun.lock` and `package-lock.json`, refresh `nix/package.nix` `npmDepsHash` or record Phase 5 deferral.
- `Cargo.lock` + `src-tauri/Cargo.toml:106` + `crates/mini-diarium-core/Cargo.toml:66`: `windows-sys` `0.61`→`0.101`.
- `CHANGELOG.md`: one `### Internal` bullet under `## [Unreleased]`.
- `docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md`: this plan, committed separately after completion.

## Non-Goals

- Bumping `windows`, `webview2-com`, Tauri, or any other crate beyond the additive `Cargo.lock` output for #423.
- Editing application source, website files, `docs/` content beyond this plan/CHANGELOG, or unrelated `package.json` ranges.
- Changing `.github/workflows/ci.yml` Playwright pins (no `@playwright/test` bump in this batch).
- Pushing to `master`, merging or closing PRs, or running hosted CI (the user pushes later).

## Assumptions

- "Pending ones" includes both open dependency PRs; the user confirmed on 2026-12-27 to integrate #423 despite the 2026-12-21 rejection. Fresh `cargo metadata` on current `master` is additive and `Build (windows-latest)` passed on the PR, so the runbook's `windows-*` guard passes.
- `es-toolkit` 1.54.0 is compatible with this project: it is dev-only transitive tooling under `mermaid`/`@mermaid-js/mermaid-cli`, no `src/` or `scripts/` file imports it, and the frontend type-check/lint/test tasks are the proof.
- The override approach is the correct way to move a transitive bun dependency without changing direct dependencies (tested in a temp copy; precedent `cross-spawn`).
- WSL `nix-portable` per `docs/NIX_WINDOWS_WSL.md` is usable on this machine; if it is not, Task 1 records the Phase 5 deferral.
- Local `Cargo.lock` keeps `windows-sys 0.61.2` for `rfd`/Tauri while adding `0.101.0` for the direct dependencies; this resolves cleanly and compiles on Windows.

## Open Questions

- Q1: PR #423 (`windows-sys` `0.61`→`0.101`) was rejected by the 2026-12-21 plan. Fresh resolution on current `master` is additive and the runbook reject rule names `windows`/`webview2-com` (not `windows-sys`), but the earlier rejection is on record. Should this plan integrate #423 or keep it rejected (applying only #444)? — Resolved by the user on 2026-12-27: integrate #423 in this plan along with #444.

## Tasks

### Task 1: Apply #444 npm bump, lockfiles, and npmDepsHash

- Status: COMPLETED
- Depends On: none
- Objective: `es-toolkit` resolves to `1.54.0` in `bun.lock` and `package-lock.json`, both lockfiles stay healthy, and `nix/package.nix` `npmDepsHash` matches the new `package-lock.json` (or the Phase 5 deferral is recorded).
- Steps:
  1. Add `"es-toolkit": "^1.54.0"` to the `overrides` block in `package.json` after `"source-map-js": "^1.2.2"`, preserving every other line and range.
  2. Run `bun install`; stop if it prints `warn: incorrect peer dependency`. Confirm `bun.lock` changes only the root override list and the `es-toolkit` entry.
  3. Run `npm install --package-lock-only --legacy-peer-deps`; confirm `package-lock.json` changes only the `es-toolkit` block and root version stays `0.11.0`.
  4. Check both lockfiles for `es-toolkit@1.54.0` and run the Flatpak completeness command from the context table; if any `node_modules/*` entry lacks `resolved`/`integrity`, delete `node_modules/`, run `npm install --legacy-peer-deps`, then `bun install`, and repeat.
  5. In WSL, follow `docs/NIX_WINDOWS_WSL.md` to run `nix-portable nix run ... nixpkgs#prefetch-npm-deps -- package-lock.json`; set `npmDepsHash` in `nix/package.nix:70` to the printed `sha256-...` hash, then remove only that temporary WSL directory.
  6. If the WSL `nix-portable` command cannot run or fails without printing a hash, record a Decision Log entry with the Phase 5 follow-up and leave `nix/package.nix` unchanged.
  7. Do not commit in this task; Task 8 commits.
- Validation: `git diff --stat` lists only `package.json`, `bun.lock`, `package-lock.json`, and (unless deferred) `nix/package.nix`; `Select-String -Path bun.lock -Pattern 'es-toolkit@1.54.0'` finds the resolution and `Select-String -Path package-lock.json -Pattern '"node_modules/es-toolkit": \{' -Context 0,3` shows `"version": "1.54.0"`; `bun install --frozen-lockfile` exits 0; the node completeness command prints `0.11.0 0.11.0 977 977 false`; `Select-String -Path nix/package.nix -Pattern 'npmDepsHash'` shows the new hash (or the Decision Log holds the deferral).
- Notes: PR #444's raw `package-lock.json` diff is not applied (old base churn). Do not run `bun update es-toolkit` without restoring `package.json`; the override avoids adding a direct dependency. Result: `package.json` override + both lockfiles resolve `es-toolkit` 1.54.0; 977/977 integrity entries and frozen install pass; `npmDepsHash` refreshed to `sha256-i84pviB+k0jSzlG9fO/XMAmPUwYSkTwezLsF9h9OiN4=` via WSL `nix-portable`.

### Task 2: Apply #423 cargo `windows-sys` bump and backend checks

- Status: COMPLETED
- Depends On: none
- Objective: Both manifests pin `windows-sys` `0.101`, repo-root `Cargo.lock` is regenerated additively, and all backend checks pass on Windows.
- Steps:
  1. Edit only the version string in `src-tauri/Cargo.toml:106` and `crates/mini-diarium-core/Cargo.toml:66` from `"0.61"` to `"0.101"`, preserving features and formatting.
  2. Regenerate `Cargo.lock` with `cargo metadata --format-version 1 | Out-Null`; do not use `cargo update -p windows-sys@0.61.2 --precise 0.101.0` because `rfd 0.18.0` needs `^0.61`.
  3. Inspect `git diff Cargo.lock`: accept only the additive `windows-sys 0.101.0` and `windows-link 0.101.0` entries and reference qualifications; stop and record a Decision Log entry if any existing `windows`/`webview2-com`/`windows-*` version changes non-additively.
  4. Run `cargo metadata --locked --format-version 1 | Out-Null`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, and `cargo build -p mini-diarium --features custom-protocol`; fix update-related failures or mark the task `BLOCKED` with the failure.
  5. Do not commit in this task; Task 8 commits.
- Validation: `git diff --stat` lists only `Cargo.lock`, `src-tauri/Cargo.toml`, and `crates/mini-diarium-core/Cargo.toml`; `git diff Cargo.lock` contains `windows-sys` `0.101.0` and `windows-link` `0.101.0`, keeps `windows-sys` `0.45.0`/`0.59.0`/`0.61.2` and `windows-link` `0.2.1`, and changes no `windows`/`webview2-com` version; all five cargo commands exit 0.
- Notes: #423's Dependabot `Cargo.lock` downgraded six transitive crates to `windows-sys 0.59.0`; the fresh resolution avoids that. The CRAP failure in the PR's CI was on an older base before `5805351b`. Result: `Cargo.lock` `+30/-15`, only adds `windows-sys`/`windows-link` `0.101.0` and reference qualifications; metadata locked, workspace tests (490 app, 926 core, 58 crypto), clippy, rustfmt, and custom-protocol build pass.

### Task 3: Run frontend type-check

- Status: COMPLETED
- Depends On: 1
- Objective: TypeScript passes with the updated npm dependency tree.
- Steps:
  1. Run `bun run type-check` from the repo root.
  2. On failure, diagnose whether it is caused by the `es-toolkit` lockfile update; fix only update-related issues and record any deviation in the Decision Log.
- Validation: `bun run type-check` exits 0.
- Notes: `es-toolkit` changes no direct app import surface; a failure likely comes from a lockfile mismatch or existing issue to surface.

### Task 4: Run frontend lint

- Status: COMPLETED
- Depends On: 1
- Objective: ESLint passes with the updated npm dependency tree.
- Steps:
  1. Run `bun run lint` from the repo root.
  2. On failure, diagnose the reported rule/file; do not edit source unless the update caused it, and record a Decision Log entry for any source edit.
- Validation: `bun run lint` exits 0.
- Notes: None.

### Task 5: Run frontend unit tests

- Status: COMPLETED
- Depends On: 1
- Objective: Vitest unit tests pass with the updated npm dependency tree.
- Steps:
  1. Run `bun run test:run` from the repo root.
  2. On failure, diagnose whether `es-toolkit` 1.54.0 caused it; record any deviation in the Decision Log.
- Validation: `bun run test:run` exits 0.
- Notes: None.

### Task 6: Run local Windows E2E

- Status: COMPLETED
- Depends On: 1, 2
- Objective: The full local E2E lane passes on Windows/WebView2 with both dependency updates and the release binary built.
- Steps:
  1. Run `bun run test:e2e:local` from the repo root.
  2. Inspect the summary; confirm every spec file passes and no WebView2, unlock, or Windows-specific regression appears.
  3. On failure, diagnose first against `windows-sys 0.101` (`screen_lock.rs`, `win_atomic.rs`) and the updated npm lockfiles; record any deviation in the Decision Log.
- Validation: `bun run test:e2e:local` exits 0 with no failing spec files.
- Notes: Takes minutes and builds the release binary; covers the `#[cfg(windows)]` code path changed indirectly by `windows-sys`. Result: all 13 spec files passed (13/13) on Windows/WebView2.

### Task 7: Add CHANGELOG Internal entry

- Status: COMPLETED
- Depends On: 1, 2
- Objective: One update bullet is recorded under `## [Unreleased]` → `### Internal` in `CHANGELOG.md`.
- Steps:
  1. Add one bullet under `### Internal` in the `## [Unreleased]` section of `CHANGELOG.md` recording the dependency updates: `es-toolkit` `1.47.1`→`1.54.0` (transitive via `mermaid`, both npm lockfiles synced, `npmDepsHash` refreshed or Phase 5 deferral), and `windows-sys` `0.61`→`0.101` in both manifests with additive `Cargo.lock`; cite PRs `#444` and `#423` and note `#423` was re-evaluated under the runbook guard.
  2. Keep the style of existing `### Internal` dependency bullets; do not edit released version sections.
- Validation: `git diff CHANGELOG.md` shows exactly one added bullet in the `## [Unreleased]` `### Internal` section (the heading is at plan-time `CHANGELOG.md:48`, before `## [0.11.0]` at plan-time `CHANGELOG.md:52`) and no other changes.
- Notes: No TODO entry exists for routine dependency updates; do not assign a TODO ID. Result: one bullet added under `## [Unreleased]` `### Internal` in `CHANGELOG.md`.

### Task 8: Create scoped dependency commits

- Status: COMPLETED
- Depends On: 1, 2, 3, 4, 5, 6, 7
- Objective: The npm, Cargo, and changelog changes are committed separately with the user's identity, without pushing.
- Steps:
  1. Set `GIT_AUTHOR_NAME`/`GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_NAME`/`GIT_COMMITTER_EMAIL` to `Francisco J. Revoredo <fjrevoredo@gmail.com>` if not inherited from config.
  2. Stage only `package.json`, `bun.lock`, `package-lock.json`, and `nix/package.nix` (if changed); commit with message `Dependency Update: bump es-toolkit to 1.54.0 (#444)`. Do not stage the plan file.
  3. Stage only `Cargo.lock`, `src-tauri/Cargo.toml`, and `crates/mini-diarium-core/Cargo.toml`; commit with message `Dependency Update: bump windows-sys to 0.101.0 (#423)`.
  4. Stage only `CHANGELOG.md`; commit with message `docs: record dependency updates (#423, #444)`.
  5. Do not push; do not commit the plan file yet (Task 10 does that after marking `COMPLETED`).
- Validation: `git log --oneline -4` shows the three new commits above `d65334b5`; `git show --stat` on each lists only its intended files; `git diff --check d65334b5..HEAD` exits 0; `git status --short` shows only the untracked plan file and the pre-existing unrelated `docs/explorations/2026-12-27-fenmark-repository-review.md` (never staged).
- Notes: No partial staging is needed because the commits touch disjoint files. If `npmDepsHash` was deferred, mention that follow-up in the npm commit body and the changelog.

### Task 9: Cleanup intermediate artifacts

- Status: COMPLETED
- Depends On: 8
- Objective: Remove discovery and validation scratch artifacts and confirm only intended final files remain.
- Steps:
  1. Remove the scratch worktree `D:/Repos/scratch/dep-pr-423-test` with `git worktree remove --force D:/Repos/scratch/dep-pr-423-test` (and remove its folder if it still exists), and remove `%TEMP%\dep-pr-test-npm`, `%TEMP%\dep-pr-test-bun`, `%TEMP%\dep-pr-test-bun2`, `%TEMP%\dep-pr-test-full`, `%TEMP%\pr444-lock.json`, plus any leftover WSL `nix-portable` temp directory.
  2. Inspect `git status --short` and `git diff --stat`; ensure no source or unintended files were changed; expected untracked entries are the plan file and the pre-existing `docs/explorations/2026-12-27-fenmark-repository-review.md` (left untouched).
- Validation: `git status --short` shows only `?? docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md` and, if still present, `?? docs/explorations/2026-12-27-fenmark-repository-review.md`; the listed scratch/temp paths do not exist; `git diff --stat` is empty.
- Notes: Keep maintainable files, generated lockfiles, and other user worktrees untouched; never delete or stage the unrelated `docs/explorations/2026-12-27-fenmark-repository-review.md`.

### Task 10: Final verification and plan record

- Status: COMPLETED
- Depends On: 9
- Objective: Run the full pre-flight checklist, mark the plan complete, commit the plan file in a separate docs commit, and leave clean unpushed history.
- Steps:
  1. Run every item in `## Pre-flight Checks`; all local items must pass before marking the plan `COMPLETED`.
  2. Mark every task `COMPLETED` with `plan-status.py <plan> set <id> "COMPLETED"`, then set the plan to `COMPLETED` with `python .agents/skills/manual-planning/scripts/plan-status.py docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md set-plan "COMPLETED"`; confirm `## Approval Gate` records the user's approval and update `## Final Verification` with the actual results.
  3. Stage only the plan file with `git add docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md`; run `python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md`, paste its clean output into `## Plan Self-Check`, re-stage the plan file, and rerun `check-plan.py` to confirm exit 0.
  4. Commit the plan file with message `docs: record completed dependency PR 423 and 444 plan` using the user's identity; do not push.
  5. Confirm `git status --short --branch` shows no task leftovers (only the unrelated untracked `docs/explorations/2026-12-27-fenmark-repository-review.md` may remain) and `git log --oneline -6` shows the four local commits above `d65334b5`.
- Validation: every Pre-flight item passes once the final check-plan run is staged; `check-plan.py` exits 0 after the final plan edit and re-stage; `git status --short --branch` shows no task changes (only the unrelated untracked `docs/explorations/2026-12-27-fenmark-repository-review.md`, if still present); `git log --oneline -6` lists the npm, Cargo, changelog, and plan commits; `git diff --check d65334b5..HEAD` exits 0.
- Notes: Hosted CI, Nix, Flatpak, and remote E2E remain unverified until the user pushes; do not claim remote checks passed. If `npmDepsHash` was deferred, the Phase 5 follow-up lives in the Decision Log and remains after push. Result: all pre-flight checks pass; local commits `b778b886`, `9f88905c`, `133d3081`, and the plan commit; Vitest 145 files/1834 tests, E2E 13/13 spec files, Cargo 490+926+58 tests.

## Project Gates

- Follow `.agents/skills/runbooks/skills/apply-dependency-prs/ENTRY.md` and the matching `procedures/npm.md` and `procedures/cargo.md` (no actions PR in this batch).
- Post-task checklist (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`): dependency-update scope requires full tests, type-check, lint, formatting checks (`bun run format:check`, `cargo fmt --all --check`), backend clippy, local E2E, and a `### Internal` `CHANGELOG.md` entry; no TODO item applies.
- Commit contract: user identity only, no LLM author, no co-author, no push; do not close or comment on PRs without explicit user approval.
- Run commands as written from the repo root in PowerShell (root `AGENTS.md` "Windows shells"); cargo commands use `--workspace` where required.
- Tracked plan convention: the plan file stays in `docs/plans/` and is committed in a separate docs commit after completion; archive later per project convention.

## Pre-flight Checks

- [x] `bun install --frozen-lockfile`
- [x] `bun run type-check`
- [x] `bun run lint`
- [x] `bun run format:check`
- [x] `bun run test:run`
- [x] `bun run test:e2e:local`
- [x] `cargo test --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo fmt --all --check`
- [x] `cargo build -p mini-diarium --features custom-protocol`
- [x] `cargo metadata --locked --format-version 1 | Out-Null`
- [x] node lockfile check prints `0.11.0 0.11.0 977 977 false`
- [x] lockfile targets: `es-toolkit@1.54.0` in both lockfiles; `windows-sys 0.101.0` in `Cargo.lock`; `windows 0.62.2` and `webview2-com 0.39.1` unchanged
- [x] `git diff --check d65334b5..HEAD`
- [x] `git status --short --branch` shows no modified tracked files (only the untracked plan file before its commit and, if present, the unrelated `docs/explorations/2026-12-27-fenmark-repository-review.md`)
- [x] `python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md` reports 0 errors (W001 until Task 10 stages the plan; after staging it exits 0)

## Decision Log

No execution entries yet. Add entries with `plan-status.py decision` before moving past a task when execution diverges, a validation is deferred, or an unplanned problem is found.

## Final Verification

Task 10 ran the complete `## Pre-flight Checks` list after cleanup and all local gates passed. The committed state shows `es-toolkit@1.54.0` in `bun.lock` and `package-lock.json` with 977/977 `resolved`/`integrity` entries and frozen install passing; `nix/package.nix` has refreshed `npmDepsHash` `sha256-i84pviB+k0jSzlG9fO/XMAmPUwYSkTwezLsF9h9OiN4=`; `Cargo.lock` adds only `windows-sys 0.101.0` and `windows-link 0.101.0` while keeping `windows 0.62.2`, `webview2-com 0.39.1`, and prior `windows-sys`/`windows-link` versions; type-check, lint, format check, Vitest (145 files, 1834 tests), local Windows E2E (13/13 spec files), workspace Cargo tests (490 app, 926 core, 58 crypto), clippy, rustfmt, custom-protocol build, and locked metadata pass; `CHANGELOG.md` has one `### Internal` bullet under `## [Unreleased]`; local commits `b778b886` (npm), `9f88905c` (Cargo), `133d3081` (changelog), and the plan commit are above `d65334b5` with no push and clean tracked worktree (only the unrelated untracked `docs/explorations/2026-12-27-fenmark-repository-review.md` remains). Hosted CI, Nix, Flatpak, and remote E2E remain pending until the user pushes; PRs #423 and #444 remain open and uncommented.

## Approval Gate

Approved by the user on 2026-12-27.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-27-integrate-pending-dependency-prs-423-and-444-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-12-27

`W001` cleared once the plan file was staged for its completion commit.

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan> resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py <plan> set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
- Keep task result Notes to at most 3 lines; use `plan-status.py note` for longer evidence.
- Before approval, the `W001` warning is expected because the plan file is untracked until its completion commit in Task 10; `Tracking: tracked` matches the project convention (`git ls-files docs/plans`). It cleared once the plan file was staged for its completion commit.
