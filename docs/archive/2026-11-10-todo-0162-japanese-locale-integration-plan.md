# TODO-0162 Japanese locale integration

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Task statuses: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED.

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-11-10 19:51 UTC
- State: Implementation and verification completed; TODO archived
- Green / Red: Frontend 1325 tests, Rust workspace, clippy, locale validation, E2E six specs, visual checks
- Next runnable: none
- Live environment: none
- Next IDs: Task 6; DEC-004
- Risks: none
- Stop: done — All plan tasks complete

## Context For A Clean Session

Repository: D:/Repos/mini-diarium, master at 01c940b; preserve existing worktree changes. SolidJS and Rust/Tauri versions are in package.json and Cargo.toml. PR #375 merged: verify with `gh pr view 375 --json state`. Japanese dictionary exists at src/i18n/locales/ja.json.

| Fact | Evidence |
| --- | --- |
| Locale map and registry are separate | src/i18n/index.ts:24; src/i18n/locales/index.ts:7 |
| Native menu requires locale labels | src-tauri/src/commands/menu.rs:13 |
| Existing Linux exception | website/docs-src/07-preferences.md:63 |
| Mixed CJK and Latin counting | src/lib/wordcount.ts; src/lib/cjk.ts |

Hard constraints: preserve the counting algorithm because other locales depend on it; preserve existing user edits in docs/todo/TODO.md and docs/pr-375-analysis.md. Follow .agents/skills/runbooks/skills/add-locale/ENTRY.md and inspect installed source before configuring third-party behavior.

## Goal

Ship selectable Japanese, accurate menu labels and spellcheck guidance, documentation and verified rendering.

## Scope

Registration, native menus, spelling policy, count wording, tests, documentation and changelog.

## Non-Goals

Changing the counting algorithm.

## Assumptions

The merged dictionary remains available in the checkout.

## Open Questions

None.

## Tasks

### Task 1: Research spelling strategy

- Status: COMPLETED
- Depends On: none
- Objective: Establish a supportable Japanese Linux dictionary strategy.
- Steps:
  1. Inspect pinned dictionary sources, resolver and upstream authoritative sources and licensing. Select an installable pair or document an exception with evidence.
  2. Inspect warning selection and design accurate Japanese guidance for native and Flatpak installs.
- Validation: Compare all locale mappings to bundled pairs and documented exceptions; record evidence.
- Notes: Follow add-locale runbook step 5.

### Task 2: Integrate Japanese

- Status: COMPLETED
- Depends On: 1
- Objective: Locale selection, native menu labels and warnings work.
- Steps:
  1. Register ja in the locale map and list; add native menu labels, Japanese default-region mapping and Flatpak packaging or exception comment.
  2. Correct warning selection and advice; cover native and Flatpak missing and available dictionaries and preserve Chinese and generic behavior. Add any new keys to every locale.
  3. Correct Japanese count wording in editor, statistics, recalculation and support milestone without changing the algorithm. Verify 日本語 = 3, Hello world = 2, 日本語 ABC = 4.
  4. Add tests for locale switching, interpolation, menu labels and warnings including regression cases.
- Validation: Run targeted tests and `cmd.exe /c bun run validate:locales`.
- Notes: Read frontend and backend domain guides.

### Task 3: Documentation and bookkeeping

- Status: COMPLETED
- Depends On: 2
- Objective: Language lists and documentation match shipped behavior.
- Steps:
  1. Run `cmd.exe /c bun run sync-languages`; update website/docs-src/07-preferences.md and regenerate static docs following website/CLAUDE.md.
  2. Add CHANGELOG.md entry.
- Validation: Inspect generated changes and guidance.
- Notes: Preserve user edits.

### Task 4: Cleanup intermediate artifacts

- Status: COMPLETED
- Depends On: 3
- Objective: Remove temporary artifacts.
- Steps:
  1. Inspect worktree and remove only scratch artifacts created by this work.
- Validation: Inspect `git status --short` and diff.
- Notes: Preserve user files.

### Task 5: Final verification

- Status: COMPLETED
- Depends On: 4
- Objective: Verify complete integration.
- Steps:
  1. Run pre-flight checks and fix failures.
  2. Use tauri-agent-dev to inspect Japanese in the real app, including menu, language switch and layout. Inspect screenshots of website language list at desktop and mobile widths per website/CLAUDE.md.
  3. After acceptance passes, archive TODO-0162 with todo-manager and verify the final diff.
- Validation: Checks pass and Japanese is readable in the actual UI.
- Notes: Record limitations.

## Project Gates

- Obtain clean Sol 6.1 plan review and resolve findings before implementation.
- Full-stack and E2E checks apply: docs/best-practices/POST_TASK_BEST_PRACTICES.md § 1.
- No commit requested.

## Pre-flight Checks

- [x] `cmd.exe /c bun run validate:locales`
- [x] `cmd.exe /c bun run type-check`
- [x] `cmd.exe /c bun run lint`
- [x] `cmd.exe /c bun run test:run`
- [x] `cmd.exe /c bun run format:check`
- [x] `cargo test --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo fmt --all --check`
- [x] `cmd.exe /c bun run test:e2e:local`
- [x] Inspect real desktop UI.

## Decision Log

None yet.

### DEC-001 — Dictionary exception

- Date: 2026-11-10
- Task: 1
- Decision: Do not bundle the discovered GoldenDict morphology resource; use a documented Japanese exception pending a verified spellchecking dictionary.
- Rationale: Pinned LibreOffice tree has no Japanese pair; the discovered project describes morphology for GoldenDict and does not establish suitability or clear redistribution terms.

### DEC-002 — Early integration work

- Date: 2026-11-10
- Task: 1
- Decision: Started locale wiring and warning tests while the research task remained in progress.
- Rationale: The pinned archive inspection established the immediate exception; remaining evidence and documentation still need review.

### DEC-003 — Final wording during E2E build

- Date: 2026-11-10
- Task: 5
- Decision: Refined the Japanese explanation while the E2E release build was underway and reran locale validation and targeted i18n tests.
- Rationale: The clarification matches the actual code-point ranges; it changes text only, not the tested flow.

## Final Verification

2026-11-10: 118 frontend files / 1,325 tests passed; workspace Rust tests and clippy passed; E2E 6/6 specs passed. Targeted locale tests and locale validation passed after a final wording-only edit made during the E2E build. Inspected Japanese General and Writing views in the Windows app and homepage and preferences page at desktop and mobile widths. Lint passed with seven pre-existing warnings.

## Approval Gate

User requested implementation when the plan is ready on 2026-11-10; requested review precedes implementation.

## Plan Self-Check

2026-11-10: `check-plan.py` — 0 error(s), 0 warning(s).

## Execution Notes

Use plan-status.py for task status and resume; record deviations before the next task.
