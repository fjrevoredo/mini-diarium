# Integrate dependency pull requests

## Metadata

- Plan Status: COMPLETED
- Archived: 2026-12-13. The open items (CI and the Nix hash) are closed: the work is on `master` and every CI job, with the Nix build, passed on `3ca2e0fc`. The task statuses below are as they were when the work stopped.
- Plan Format: manual-planning v2.1.0
- Template: simple
- Tracking: tracked

## Status Legend

- Tasks: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED.

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-02 22:36 UTC
- State: Reviewed Cargo group and Nix hash committed or ready; incompatible frontend majors and CI remain pending
- Green / Red: Locked Rust tests, clippy, custom-protocol and release builds, E2E 6 specs, type-check, lint and WSL documentation checks passed
- Next runnable: 9
- Live environment: none
- Next IDs: Task 10; DEC-008
- Risks: Solid 2, i18n 3 and jest-dom 8 remain incompatible with current Vite plugin peers; full Nix build and CI remain unverified
- Stop: gate — Frontend peer-compatible releases and authorized push or CI remain outstanding

## Context For A Clean Session

Repository D:/Repos/mini-diarium, master at 3b1ef10ad447d96b9c8483cefd4a10bcaf4701bd (git rev-parse HEAD); clean before plan creation (git status --short).
The dependency runbook is .agents/skills/runbooks/skills/apply-dependency-prs/ENTRY.md. package.json:76 defines frontend dependencies; crates/mini-diarium-core/Cargo.toml contains rusqlite. package.json and package-lock.json both report version 0.9.0.
Installed node_modules/@kobalte/core/package.json:77 and node_modules/vite-plugin-solid/package.json:68 require Solid 1; .github/workflows/nix.yml:32 runs Nix on Ubuntu. Installed peer metadata describes the current versions only; check candidate package versions and peer ranges before concluding whether an upgrade is possible.
The seven PRs remain open (verify with `gh pr list --state open --limit 100`). #393 and #394 manifest changes are not applied, #396 resolves cross-spawn 7.0.6 in both lockfiles (package-lock.json:7113 and bun.lock:947), and #389 retains rusqlite 0.41 (crates/mini-diarium-core/Cargo.toml:38). #395 targets Cargo.lock only; compare each resolved package against its PR rather than assuming every one is pending. #391 and #392 modify workflow pins. The npm lockfile project version matches package.json, which checks only project-version freshness, not the integrity of every dependency.
PR #395's diff contains Windows package names as unchanged context, but no added or removed Windows dependency lines in the initial inspection; repeat a full package-level comparison of both Cargo diffs before execution.
Both npm lockfiles and the Nix hash must remain synchronized to support Flatpak and Nix. Windows and webview2-com must follow Tauri because incompatible versions cause type failures (runbook cross-cutting gotchas).

## Goal

Integrate all safely applicable pending dependency updates, recording any concrete incompatibility.

## Scope

- #396 cross-spawn 7.1.2; #393 Tauri CLI 2.12.6, jest-dom 8.0.0, eslint-plugin-solid 0.20.1.
- #394 i18n 3.0.0, Tauri API 2.12.5, nine Tiptap packages 3.35.0, browserslist 4.29.6, DOMPurify 3.5.0, lucide-solid 1.78.0, Solid 2.0.3.
- #395 tauri 2.12.7, tauri-plugin-opener 2.7.3, zeroize 1.9.2, rand 0.10.4, env_logger 0.11.12, libloading 0.9.1, tauri-build 2.7.6; #389 rusqlite 0.43.0.
- #392 SignPath 3.2 and #391 install-nix-action 32.0.0. Recheck all PRs and existing versions with gh pr diff before execution.

## Non-Goals

- Push, merge or close PRs. CI-only verification remains pending until an authorized push.

## Assumptions

- Action v32 removes Intel Mac support but the repository workflow uses Ubuntu.
- Attempt Solid 2 only when ecosystem compatibility is established; record specific blockers. A partial application does not mean all PRs were integrated and does not qualify this plan as completed.

## Open Questions

None.

## Tasks

### Task 1: Evaluate compatibility

- Status: COMPLETED
- Depends On: none
- Objective: Determine safe updates and migrations.
- Steps: Read PR metadata and diffs and compare each target with the workspace, recording applied, partially applied, or pending state. Read major-version release notes and candidate package peer metadata; inspect #395 and #389 for prohibited Windows changes; assess Solid 2 compiler and UI compatibility, including i18n and Kobalte. Inspect actual installed or candidate source before applying any plan step configuring a third-party extension, framework, or WebView.
- Validation: `gh pr list --state open --limit 100`; `gh pr diff 395`; `gh pr diff 389`; `rg -n 'solid-js' node_modules/@kobalte/core/package.json node_modules/vite-plugin-solid/package.json`.
- Notes: Do not silently force incompatible peers. If a candidate contradicts a planned configuration, stop and surface the discrepancy as required by the repository instructions.

### Task 2: Apply npm updates

- Status: COMPLETED
- Depends On: 1
- Objective: Apply compatible #393, #394 and #396 updates.
- Steps: Apply eligible version strings in package.json without reordering; use targeted package-manager updates for cross-spawn (a lockfile-only transitive bump), then run `cmd.exe /c bun install` and `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`. Verify resolved target versions in both lockfiles, lockstep Tiptap and Vitest peers, and all applicable npm lockfile resolved/integrity fields. Never hand-edit lockfiles. If fields are missing, use the npm procedure's full-install repair after checking node_modules for user-owned data. Compute npmDepsHash using `nix run nixpkgs#prefetch-npm-deps -- package-lock.json` where available; if unavailable, record that Nix is stale and the exact post-push follow-up. Commit only intentionally changed files with the configured user identity and no attribution: Dependency Update: npm dependencies.
- Validation: `rg -n 'cross-spawn@|node_modules/cross-spawn' bun.lock package-lock.json`; `git diff --stat`; inspect both lockfiles for each target and missing resolved/integrity entries.
- Notes: Both lockfiles and the locally calculated Nix hash are committed. The rootless WSL calculation used the same hash with current Nixpkgs and the revision pinned in flake.lock.

### Task 3: Type-check

- Status: COMPLETED
- Depends On: 2
- Objective: Verify frontend types.
- Steps: Run the type checker and resolve update-related failures.
- Validation: `cmd.exe /c bun run type-check`.
- Notes: None.

### Task 4: Lint

- Status: COMPLETED
- Depends On: 2
- Objective: Verify frontend lint.
- Steps: Run lint and resolve update-related failures.
- Validation: `cmd.exe /c bun run lint`.
- Notes: None.

### Task 5: Frontend tests

- Status: COMPLETED
- Depends On: 2
- Objective: Verify frontend tests.
- Steps: Run the frontend test suite and resolve update-related failures.
- Validation: `cmd.exe /c bun run test:run`.
- Notes: None.

### Task 6: Apply Cargo updates

- Status: COMPLETED
- Depends On: 1, 2
- Objective: Integrate #395 and #389 if compatible.
- Steps: For #395, use the lockfile-only procedure and target the old installed package ID with cargo update -p and --precise target where disambiguation is necessary; for #389 use the manifest procedure and update rusqlite. Inspect resulting lockfile for prohibited Windows changes; abort the affected update if found. Check targets against each PR, then commit: Dependency Update: Rust dependencies.
- Validation: `cargo test --workspace`; `cargo build -p mini-diarium --features custom-protocol`; `git diff Cargo.lock crates/mini-diarium-core/Cargo.toml`; `git diff --stat`.
- Notes: Inspect actual source before changing APIs.

### Task 7: Apply Actions updates

- Status: COMPLETED
- Depends On: 1, 6
- Objective: Integrate #391 and #392.
- Steps: Review v32 release notes and runner compatibility; apply exact PR SHAs; commit Dependency Update: GitHub Actions.
- Validation: `actionlint .github/workflows/nix.yml .github/workflows/release.yml`; `gh workflow view nix.yml --yaml`; `git diff --stat`.
- Notes: Use runbook YAML fallback if actionlint is unavailable; remote workflow view verifies the prior remote revision before push.

### Task 8: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 3, 4, 5, 6, 7
- Objective: Remove task-only artifacts.
- Steps: Inspect generated and temporary files; remove only task-created scratch files; assess CHANGELOG according to post-task checklist.
- Validation: `git status --short`; `git diff --stat`.
- Notes: Preserve user files.

### Task 9: Final Verification

- Status: BLOCKED
- Depends On: 8
- Objective: Verify combined changes and record blockers.
- Steps: Run pre-flight checks and post-task checklist; record results and commit the completed plan.
- Validation: `git status --short`; `git log -5 --oneline`.
- Notes: Do not mark the plan completed while PR compatibility, Nix hash or required CI checks remain unresolved.

## Project Gates

- Follow docs/best-practices/POST_TASK_BEST_PRACTICES.md; add an appropriate CHANGELOG entry and record that this task did not originate from a TODO. Its dependency-update E2E requirement is broader than the runbook's exemption, so run local E2E.
- CI/build changes require the affected pipeline once; local actionlint and a remote workflow view do not validate the modified workflow in GitHub. Under the runbook's no-push scope, record the affected CI runs and any stale Nix hash as outstanding, and do not claim final completion.
- The npm procedure requires approval before implementation.

## Pre-flight Checks

- [ ] `cmd.exe /c bun run type-check`
- [ ] `cmd.exe /c bun run lint`
- [ ] `cmd.exe /c bun run test:run`
- [ ] `cargo test --workspace`
- [ ] `cargo build -p mini-diarium --features custom-protocol`
- [ ] `actionlint .github/workflows/nix.yml .github/workflows/release.yml`
- [ ] `cmd.exe /c bun run test:e2e:local`
- [ ] `cmd.exe /c bun run format:check`
- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] Affected CI workflows pass on the pushed final commit; if a push has not been authorized, record this as pending.

## Decision Log

None yet.

### DEC-001 — Defer incompatible Solid and jest-dom majors

- Date: 2026-12-02
- Task: 1
- Decision: Retain Solid 1, i18n 2 and jest-dom 7 while applying compatible grouped updates.
- Rationale: Published vite-plugin-solid 2.11.17 peers require solid-js ^1.7.2 and jest-dom through 7; i18n 3 requires Solid 2 and @solidjs/web 2.

### DEC-002 — Pin transitive cross-spawn

- Date: 2026-12-02
- Task: 2
- Decision: Use a cross-spawn 7.1.2 override to regenerate both lockfiles.
- Rationale: Bun update on a transitive package added an unrelated direct major dependency; removed that direct dependency and used the existing override mechanism to force the security update.

### DEC-003 — Continue independent updates before Nix follow-up

- Date: 2026-12-02
- Task: 2
- Decision: Run Cargo and Actions work while npm hash and final verification remain pending.
- Rationale: Nix is unavailable locally and no push is authorized; the ecosystems can be verified independently.

### DEC-004 — Defer env_logger update

- Date: 2026-12-02
- Task: 6
- Decision: Apply other Cargo updates and hold env_logger 0.11.12.
- Rationale: The targeted update caused non-additive windows-sys dependency changes, prohibited by the Cargo runbook; the other targeted updates did not.

### DEC-005 — Keep Tauri minor versions aligned

- Date: 2026-12-02
- Task: 2
- Decision: Use tilde ranges for the npm Tauri API and CLI in the 2.12 series.
- Rationale: E2E release build failed because caret ranges resolved npm Tauri 2.13 while Rust Tauri resolves 2.12.7.

### DEC-006 — Compute Nix hash locally

- Date: 2026-12-02
- Task: 2
- Decision: Use a temporary rootless Nix environment in WSL to compute npmDepsHash without pushing.
- Rationale: The approved plan allowed a local Nix calculation; portable Nix with proot made it available.

### DEC-007 — Apply reviewed upstream Cargo resolution

- Date: 2026-12-02
- Task: 6
- Decision: Apply PR 395 lockfile resolution and re-resolve rusqlite from that baseline.
- Rationale: The GPT-6.2 Sol review identified that the PR resolution avoids the Windows dependency churn caused by a fresh targeted update; verified in a scratch copy.

## Final Verification

Review all PRs against final changes and test results. If the hash cannot be computed locally, after an authorized push inspect the exact commit's Nix run, retrieve the stale-hash annotation, update nix/package.nix, commit the correction and verify Nix CI on the follow-up commit. Distinguish an unavailable CI run from a successful one.

## Approval Gate

Approved by the user on 2026-12-02.

## Plan Self-Check

2026-12-02, after staging the plan:

```text
0 error(s), 0 warning(s)
```


## Execution Notes

Use plan-status.py to maintain task states and resume; log deviations before proceeding.
