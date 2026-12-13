# Local agent setup

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.0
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

- Updated: 2026-12-13 11:04 UTC
- State: Local setup implemented and verified on Windows. PR checks are tracked separately.
- Green / Red: 113 script tests and 1371 frontend tests passed. The frontend install scan timed out once and passed alone and on full rerun.
- Next runnable: none
- Live environment: none
- Next IDs: none
- Risks: External compiler caching was not evaluated because sccache is not installed.
- Stop: done

## Context For A Clean Session

- Repository: Fenmark, branch feat/agent-local-setup, base origin/master e2568829. Confirm with git status -sb.
- Stack and versions that matter: Windows PowerShell, Node, Bun, Tauri v2, Rust workspace, WebView2. See package.json, rust-toolchain.toml and .github/workflows/ci.yml.
- Exact commands:
  - Test: `cmd.exe /c bun run test:scripts`
  - Lint: `cmd.exe /c bun run lint`
  - Build: `cmd.exe /c bun run build`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Review input | 2026-12-13-local-agent-setup.md in the review worktree. The requested outcomes are restated below. | Maintainer request |
| Baseline | Probe needs final state. Stop kills recorded PID trees. | scripts/agent-dev/probe.ts:45 and stop.ts:70 at e2568829 |
| Port coupling | Strict 1420 and conditional HMR 1421 | vite.config.ts:67 and src-tauri/tauri.conf.json:8 |
| Startup | A data override bypasses active filename | src-tauri/src/commands/auth/auth_journals.rs:40 |

### Hard constraints

1. Never attach, terminate or delete based on port or PID alone. A stale record could point at a different checkout.
2. Keep automation external to production. Never record request bodies, secrets, environment dumps or journal text.

## Goal

Implement the seven capabilities of the local setup review and prove they work on Windows.

## Scope

Read-only doctor, owned launch/status/probe/stop, deterministic fixtures and IPC, repeat build measurements, tool selection and scoped cleanup.

## Non-Goals

No changes to production journal behavior, application fixes, CI publication, or automatic machine-wide installs.

## Assumptions

Use the repository's existing dependencies and Windows desktop target. CI version differences are diagnostics unless a real prerequisite fails.

## Open Questions

None.

## Tasks

### Task 1: Read-only preflight

- Status: COMPLETED
- Depends On: none
- Objective: Diagnose a checkout before installing anything.
- Steps:
  1. Build agent:doctor as a Node script using local tools only. Report Git root, branch, revision, dirty paths, tool/CI drift, WebView2, free space, hooks, mirrors, lock and workspace checks, binary availability and port owners. Include fixes, shell guidance and structured outcomes.
- Validation: Exercise missing-tool, mismatched manifest, normal and dirty cases with node --test scripts/agent-dev.test.mjs and live doctor.
- Notes: None.

### Task 2: Isolated lifecycle

- Status: COMPLETED
- Depends On: 1
- Objective: Start and recognize only an owned loopback instance, including concurrent worktrees.
- Steps:
  1. Choose available CDP and Vite ports per checkout and share Vite HMR on loopback. Feed effective URL to Tauri and discovery. Publish atomic startup, build, ready, failure and stale state, with bounded redacted reasons. Verify process ancestry, start time, executable, checkout, profile and listeners before interaction or termination. Keep the existing launcher commands and explicit real-profile option isolated from fixtures.
- Validation: Test foreign listener, duplicate launch, wrong profile, reused PID, late page, invalid state and timeout. Verify probe, status and stop on Windows.
- Notes: None.

### Task 3: Scoped retention and build efficiency

- Status: COMPLETED
- Depends On: 2
- Objective: Provide safe restarts, bounded resources and reproducible cache measurements.
- Steps:
  1. Separate native close from forced stop and restart. Keep fixtures only when requested. Add report-only cleanup by default, explicit apply with age and ownership checks, ignore foreign paths and shared caches. Measure cold and warm builds, disk use and simultaneous startup. Preserve Vite exclusions.
- Validation: Exercise cleanup refusal for live sessions, foreign roots, links and recent data and removal for expired owned test artifacts. Record measurements and caching decision.
- Notes: None.

### Task 4: Synthetic journals and controlled IPC

- Status: COMPLETED
- Depends On: 2
- Objective: Run repeatable external checks without production debug hooks.
- Steps:
  1. Seed empty, paired same-ID, multi-entry, shared image, attachment-only, snapshot and large mixed-language fixtures via existing app APIs. Verify distinct files, markers and counts after reopening. Implement an external driver to pause request or response, fail once, release, assert counts and restore fetch in finally. Use synthetic data only and allowlist evidence.
- Validation: Test all modes, timeout and exception recovery. Run every preset and controls against the sandboxed desktop and verify counts after reopen.
- Notes: None.

### Task 5: Integration and operator guidance

- Status: COMPLETED
- Depends On: 3, 4
- Objective: Make the full workflow discoverable and demonstrate two concurrent isolated sessions.
- Steps:
  1. Document commands and diagnostics in the canonical skill. Verify dependency metadata and changelog. Launch two distinct worktrees, check different ports and profiles, close one, verify the survivor and remove only owned .agent-dev/sandbox via the verified stop command.
- Validation: Record observed results, false-start controls, remaining machine limitations and a clean survivor check.
- Notes: None.

### Task 6: Cleanup Intermediate Artifacts

- Status: COMPLETED
- Depends On: 5
- Objective: Leave only intended changes.
- Steps:
  1. Remove owned temporary worktree, generated probes and sandbox after verification. Inspect git status and diffs.
- Validation: No unintended changes or active owned listeners.
- Notes: None.

### Task 7: Final Verification

- Status: COMPLETED
- Depends On: 6
- Objective: Verify the integrated branch.
- Steps:
  1. Run Pre-flight Checks, review staged diff and record evidence. Commit: scoped local development tooling and documentation.
- Validation: All applicable gates pass or the blocker is recorded.
- Notes: None.

## Project Gates

Use repository post-task rules, inspect installed integration code first and keep generated skill mirrors out of Git. No originating TODO. Update the changelog and check both lockfiles for script-only changes.

## Pre-flight Checks

- [x] `cmd.exe /c bun run test:scripts` passed 113 tests.
- [x] `cmd.exe /c bun run check:test-runners` covered 143 tracked test files.
- [x] `cmd.exe /c bun run type-check` passed.
- [x] `cmd.exe /c bun run lint` passed with 16 warnings in unchanged frontend files.
- [x] `cmd.exe /c bun run build` passed.
- [x] `git diff --check` and desktop evidence reviewed. Frontend and tooling formatting passed.

## Decision Log

The independent reviewer approved the design and requested executable local runners, exclusive per-checkout launch ownership, listener teardown checks, verified database paths and snapshot restore, plus a sibling sentinel and TAURI_DEV_HOST test. These were applied in tasks 1–5.

## Final Verification

Require the task 5 evidence and clean pre-flight checks. Create the requested PR and check CI before handoff.

## Approval Gate

Approved by the maintainer on 2026-12-13 in the request to implement after review.

## Plan Self-Check

Run 2026-12-13 with check-plan.py --strict.

    0 error(s), 0 warning(s)

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.

### Windows verification notes

- Doctor detected the existing listener on 9222, differing Node and Bun versions, missing skill mirrors in an isolated install, the three Cargo packages and WebView2. Both lockfile generators produced unchanged dependency data.
- Two simultaneous cold launches initially selected the same unbound debugging port. The foreign owner was rejected. Kernel-lifetime reservations now bridge startup. Detaching the hidden Tauri launcher preserves its identity after the initiating shell exits.
- Repeated concurrent runs used Vite 1420/1421 and CDP 9223/9224. The first checkout inherited TAURI_DEV_HOST. Stopping either left the other responsive. A sibling sentinel survived. Explicit port collision and duplicate start failed safely. A forced short deadline produced failed status and verified shutdown.
- The initial Cargo build reported 94 seconds. The unchanged warm build reported 0.66 seconds during the sibling build and 0.39 seconds alone. The partially built sibling finished in 63 seconds. The two targets measured 6,791,805,531 and 6,792,329,808 bytes. No shared writable build cache or stale binary was observed. No sccache was installed. Retain normal incremental compilation and package caches without installing a shared compiler cache.
- Dry-run retention listed only the expired record. Applying it left the retained sandbox intact. Native window close produced stale status. A Tauri CLI panic during one restart was reported as launcher exit. A retained restart succeeded without changing fixture data.
- All seven presets, including 1,000 mixed-language entries, verified through Rust after reopen. The driver now waits for rendered controls after an initial startup race. A subsequent restart verified the pair without auto-unlock errors. All three IPC modes passed. These checks cover Windows and synthetic journals only.
