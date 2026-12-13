# Apply dependency PRs 400 to 406

## Metadata

- Plan Status: IN PROGRESS
- Plan Format: manual-planning v2.1.0
- Template: simple
- Tracking: tracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-13 14:20 UTC
- State: The independent review findings for draft PR #407 are handled in the working tree. Not yet committed or pushed.
- Green / Red: 1,396 frontend and 115 script tests, patch coverage 96.8%, type-check, lint and format pass. Hosted CI: 16/16 on 48bb57e3.
- Next runnable: 8
- Live environment: none
- Next IDs: Task 10; DEC-010
- Risks: OS auto-lock loses a pending edit (TODO-0170, also on master). Auto-lock was checked in the dev app, not in a packaged build.
- Stop: ask — The maintainer must approve the commit and push, then CI must pass on the new head before merge.

## Context For A Clean Session

- Repository `D:/Repos/mini-diarium`, master at `3ca2e0fc7c5ec2f47175055daba7f96cc7277e10`; tracked files clean with unrelated untracked documents (`git status --short --branch`).
- `.agents/skills/runbooks/skills/apply-dependency-prs/ENTRY.md` routes #405–#406 to npm and #400–#404 to Actions; `gh pr list --state open --json number,labels,files` verifies inventory.
- `package.json:3` and `package-lock.json:3` both report 0.9.0. PR changes are pending, with no overlapping manifest changes (`gh api repos/fjrevoredo/mini-diarium/pulls/405/files` and the corresponding command for 406).
- #405 targets Tauri CLI 2.13.0, jest-dom 8.0.0, Node types 26.6.11, coverage-v8 5.1.2, ESLint 10.16.0, typescript-eslint 8.74.0, Vite 8.4.0, undici 8.14.0. #406 targets Kobalte 2.0.0, i18n 3.0.1, Tauri API 2.13.0, nine Tiptap packages 3.35.1, marked 18.3.0 and Solid 2.0.4.
- #405 also targets resolved `vitest` and `@vitest/ui` 5.1.2 without changing their manifest ranges (`gh pr view 405 --json body`). Verify all three Vitest packages in both lockfiles.
- #400/#403 update CodeQL init and analyze to `915412ff23e8b7659517e607487dbeae018f2934`; #402 updates release action to 3.0.5; #404 updates install-nix-action to 32.1.0; #401 updates cache-apt-pkgs-action to 2.0.0 (`gh pr diff <number>`).
- #405 and #406 fail frozen Bun lockfile and Nix hash checks. #401 Linux build fails executing `login.preinst` on cache restore. #404 macOS build was cancelled (`gh run view 47830163133 --job 146678301935 --log`).
- Installed `vite-plugin-solid` declares `solid-js: ^1.7.2` and jest-dom through 7 (`node_modules/vite-plugin-solid/package.json`); the proposed Solid 2 and jest-dom 8 require a verified compatible compiler and test integration.
- The [Solid 1-to-2 migration guide](https://docs.solidjs.com/migration/from-solid-1/) requires coordinated runtime, `@solidjs/web`, JSX compiler and integration changes. Writes are staged, effects use separate tracked/side-effect phases, and `createResource`, `batch`, `onMount`, and `Suspense` have replacements with different behavior.
- Current boundaries include `src/index.tsx:2`, `tsconfig.json:15`, `vite.config.ts:2`, and `vitest.config.ts:2`; resources include `src/components/timeline/Timeline.tsx:27` and preferences font/spellcheck components. Atomic editor hydration uses `batch` in `src/components/layout/editor-panel/entryHydration.ts:60`; lock effects are in `src/App.tsx:30`.
- Whole-journal restore cancels pending saves and invalidates the editor hydration marker (`src/state/entries.ts:54`, `src/components/layout/editor-panel/useEntryLifecycle.ts:266`); staged setters can change the ordering that protects restored content.
- `lucide-solid@1.88.0` advertises `solid-js: ^1.4.7`, and `@solidjs/testing-library@0.8.10` has not been proven compatible by its broad peer range (`cmd.exe /c npm view lucide-solid@latest peerDependencies --json`; same command for the testing library). No assumption is made that ignoring peer warnings makes these safe.
- Upstream [apt action v2.0.2](https://github.com/awalsh128/cache-apt-pkgs-action/releases/tag/v2.0.2) fixes the precise dpkg environment failure in #401; v2.0.3 is the latest stable checked on 2026-12-07, tagged commit `e229f87d784465340debff6031d8a0debd72b2ee` (`gh api repos/awalsh128/cache-apt-pkgs-action/git/ref/tags/v2.0.3`). Confirm release, source and digest at execution.
- Flatpak builds use Node 20 and `npm ci --offline --legacy-peer-deps` followed by `npm run build` (`flatpak/io.github.fjrevoredo.mini-diarium.yml:7`, `:81`); CI uses Bun 1.2 and runs coverage and stateful E2E (`.github/workflows/ci.yml:25`, `:206`, `:625`). The Windows default Node version can differ (`~/.device/toolchains.md`).
- The Solid 2 compiler plugin `@solidjs/vite-plugin@3.0.1` requires Node `>=22.12.0` (`cmd.exe /c npm view @solidjs/vite-plugin@3.0.1 engines --json`). The Freedesktop Node 24 SDK extension has a `branch/25.08` branch (`gh api repos/flathub/org.freedesktop.Sdk.Extension.node24/branches/branch%2F25.08`); availability in the actual build remotes still needs verification.
- Official Flathub Node 24 SDK refs on branch 25.08 return HTTP 200 for [x86_64](https://dl.flathub.org/repo/refs/heads/runtime/org.freedesktop.Sdk.Extension.node24/x86_64/25.08) and [aarch64](https://dl.flathub.org/repo/refs/heads/runtime/org.freedesktop.Sdk.Extension.node24/aarch64/25.08); the [SDK manifest](https://github.com/flathub/org.freedesktop.Sdk.Extension.node24/blob/e54e510acd14/org.freedesktop.Sdk.Extension.node24.yaml) builds Node 24.23.0. [GNOME 50 source](https://gitlab.gnome.org/GNOME/gnome-build-meta/-/raw/gnome-50/elements/freedesktop-sdk.bst) selects Freedesktop SDK 25.08. This does not prove a Fenmark build succeeds.
- The pinned nixpkgs revision in `flake.lock:9` defaults to Node 24 and its [Node 24 definition](https://github.com/NixOS/nixpkgs/blob/331800de5053fcebacf6813adb5db9c9dca22a0c/pkgs/development/web/nodejs/v24.nix) is 24.15.0. A local semver audit of the existing npm lock found 20 WebdriverIO entries incompatible with 24.15.0 and zero entries incompatible with 24.22.1 or 24.23.0; this is a metadata check, not a Nix failure.
- `@solidjs/vite-plugin@3.0.1` declares `@testing-library/jest-dom` as an optional peer through 7, while #405 proposes 8 (`cmd.exe /c npm view @solidjs/vite-plugin@3.0.1 peerDependencies peerDependenciesMeta --json`). The [npm documentation](https://docs.npmjs.com/cli/v11/using-npm/config#legacy-peer-deps) states that legacy peer mode ignores peer requirements; successful installation does not establish compatibility.
- [Bun documentation](https://bun.com/docs/runtime#bun) says package executables normally honor their Node shebang; `node_modules/vite/bin/vite.js:1` uses that shebang, and `src-tauri/tauri.conf.json:9` invokes `bun run build`. Verify actual execution and Node version on every production job rather than assuming Bun replaces Node.

### Hard constraints

1. Preserve unrelated untracked files to avoid losing the user's work.
2. Regenerate both lockfiles; a stale Bun lock breaks CI and missing npm integrity breaks Flatpak offline installs (`procedures/npm.md`).
3. Compute the Nix hash for the final npm lockfile or record the necessary follow-up; an old hash breaks Nix (`nix/package.nix`).
4. Push scoped commits only to `deps/pr-400-406-solid2` and update draft PR #407 as authorized in the handoff.
5. Keep journal encryption, persistence, network isolation and all three auto-lock paths intact (`.agents/skills/security-stance/SKILL.md`); a scheduling regression can lose entries or leave a journal unlocked.
6. Do not bypass an incompatible peer or silence Solid diagnostics as evidence of compatibility; resolve, replace with a verified compatible dependency, or stop and report the blocker.

## Goal

Integrate the seven dependency PRs in draft PR #407, including an application-level Solid 2 migration, and validate journal behavior and packaging.

## Scope

- PRs #400–#406, Solid 2 renderer/compiler, application migration and compatible third-party integrations; use the fixed apt action patch after verifying it.

## Non-Goals

- Push to master, mark the draft ready, merge, release, or manually close dependency PRs.

## Assumptions

- No Cargo PR is open (`gh pr list --state open --json number,labels,files`); check Tauri API compatibility with the Rust backend. This is a client-only SPA, so SSR/hydration validation is not applicable unless a dependency introduces it (`vite.config.ts`, `src/index.tsx`).

## Open Questions

- None. The user requested all updates and necessary compatibility fixes, and requested review of this revised plan before implementation (2026-12-07).

## Tasks

### Task 1: Baseline and compatibility inventory

- Status: COMPLETED
- Depends On: none
- Objective: Establish a Solid 1 baseline and a source-backed Solid 2 compatibility matrix.
- Steps:
  1. Record existing results from `cmd.exe /c bun run type-check`, `cmd.exe /c bun run test:run`, `cmd.exe /c bun run build` and `cmd.exe /c bun run test:e2e:local`; distinguish pre-existing failures.
  2. Inventory removed Solid imports, effects, resources, signal write/read boundaries, Kobalte components, Lucide icons, testing library and Tauri APIs; inspect installed and target source, release notes, peer requirements and the migration guide.
  3. Identify supported Solid 2 versions or source-backed replacements for every integration. In particular evaluate Lucide and testing library runtime behavior; stop and report if no safe option exists. Verify #401 upstream fix, runner requirements and exact immutable tag SHA.
- Validation: `rg -n 'solid-js/(web|store)|createResource|\bbatch\b|createEffect|onMount|Suspense' src`; `cmd.exe /c npm view @solidjs/vite-plugin peerDependencies --json`; `gh pr view 401 --json body`.
- Notes: Do not treat successful installation or broad peer ranges as proof of runtime compatibility.

### Task 2: Migrate Solid runtime and app

- Status: COMPLETED
- Depends On: 1
- Objective: Preserve app behavior under Solid 2 and compatible integrations.
- Steps:
  1. Apply the audited full dependency set from both npm PRs, runtime, `@solidjs/web`, supported `@solidjs/vite-plugin` and verified integration packages to the manifest together; run `cmd.exe /c bun install` to install the working set. Update JSX import source and Vite/Vitest configuration and migrate renderer and DOM JSX imports.
  2. Convert effects, lifecycle, context, control flow and resource loading/error/refresh behavior by subsystem using the upstream guide; audit immediate signal reads and use synchronous flushing only where a documented imperative invariant requires it.
  3. Preserve atomic id/title/body/hydration and flush-before-navigation behavior in editor code; verify lock, unlock, idle, focus-loss and OS-lock paths, dialogs and cleanup in both development and production execution.
  4. Add focused regression tests for changed scheduling and async behavior, covering editor switching/save/lock, journal switch with late IPC, overlapping lock triggers, cancelled navigation, stale results, timeline and preference resources, menus/dialogs and relevant component events. Test whole-journal restore with a dirty editor and queued save: after restore and reopen, the restored body must survive and no stale save may overwrite it. Verify new regression guards fail on the broken behavior before fixing it.
- Validation: `cmd.exe /c bun run type-check`; targeted Vitest tests for changed editor, lock, resources and UI; `cmd.exe /c bun run build`; inspect Solid development diagnostics and `rg -n 'solid-js/(web|store)|createResource|\bbatch\b' src` (no matches expected; exit 1 means success).
- Notes: A type check alone does not establish integration or scheduling correctness. Consult `.agents/skills/security-stance/SKILL.md` and `src/CLAUDE.md` before altering persistence or lock code.

### Task 3: Apply remaining npm updates and lockfiles

- Status: COMPLETED
- Depends On: 2
- Objective: Finalize both npm PRs and generate reproducible packaging inputs after the migration.
- Steps:
  1. Verify all PR manifest targets applied in Task 2; keep all Tiptap versions aligned, and resolve `vitest`, `@vitest/ui`, and `@vitest/coverage-v8` to compatible matching versions at least 5.1.2. Verify Tauri API/backend compatibility and relevant IPC behavior.
  2. Run `cmd.exe /c bun install` and `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`; inspect peer warnings and explicitly list entries missing either npm `resolved` or `integrity`. Correct incomplete lockfile generation per runbook without hand-editing locks.
  3. Independently audit peer requirements, including `eslint-plugin-solid`, the optional Solid plugin / jest-dom 8 mismatch and Solid integrations, because `--legacy-peer-deps` suppresses npm enforcement; inspect both lockfiles for a single compatible Solid major and correct runtime exports. For jest-dom, first look for an upstream plugin release explicitly accepting 8; otherwise inspect the plugin and jest-dom sources and establish compatibility through focused dev and production test runs, including matcher setup and coverage. If a supported or source-backed, tested resolution cannot be established, leave #405 incomplete and report the blocker rather than silently overriding its peer range.
  4. Check target dependencies' engine requirements against actual Node/Bun versions in CI and Flatpak. Upgrade the Flatpak SDK extension and binary path to verified Node 24 on branch 25.08 and update `.github/workflows/ci.yml` jobs `flatpak`, `lint`, `test`, `build-linux`, `build-other`, and `e2e`; `.github/workflows/release.yml` job `build-release`; `.github/workflows/msstore-publish.yml` job `publish-msstore`; and Flatpak maintenance documentation. Check the publisher and WinGet Node uses independently rather than changing them without a build need. Follow `.agents/skills/flathub-maintenance/SKILL.md`; inspect both local and Flathub manifest context without pushing. Use Node >=24.22.1 for CI/test jobs while rechecking the final resolved lockfile; exercise a clean npm install and production build in an isolated copy. Validate actual generated npm sources and offline Flatpak builds on x86_64 and aarch64 when available; identify architecture-specific unverified results. If the required toolchain is unavailable, record the limitation and do not claim a Flatpak build passed.
  5. Compute the final `npmDepsHash` using rootless WSL in `docs/NIX_WINDOWS_WSL.md` and run the actual Nix build; investigate the pinned Node 24.15.0's test dependency engine warnings and change Nix only if required. If unavailable, record the blocker and the required CI follow-up. Verify changed versions in both lockfiles and include any required workflow pins. After any later dependency remediation, regenerate and revalidate both lockfiles and the hash.
- Validation: `git diff -- package.json bun.lock package-lock.json nix/package.nix`; `cmd.exe /c bun install --frozen-lockfile`; clean Node 24 `npm ci --legacy-peer-deps` and `npm run build` in an isolated copy; verify Flatpak manifest rewrite and matching SDK branch; compare actual resolved versions and Flatpak integrity using npm procedure.
- Notes: Never commit mismatched lockfiles or treat an unverified Nix hash as valid.

### Task 4: Apply Actions updates

- Status: COMPLETED
- Depends On: 1
- Objective: Update workflow pins with a fix for #401's known restore failure.
- Steps:
  1. Apply #400, #402, #403 and #404; update both CodeQL references together. For #401, use verified immutable v2.0.3 or later stable patch containing upstream #329 rather than failing v2.0.0, subject to review of subsequent changes.
  2. Inspect action source and inputs, then require a GitHub-hosted cold-cache and warm-cache run of the affected Linux jobs before claiming CI validation. Record that this remains pending if no push occurs.
- Validation: `cmd.exe /c actionlint .github/workflows/codeql.yml .github/workflows/release.yml .github/workflows/nix.yml .github/workflows/ci.yml .github/workflows/benchmark.yml`; `gh workflow view ci.yml --yaml`.
- Notes: The GitHub API returns the pushed workflow, not local edits; actionlint cannot reproduce cache restores.

### Task 5: Type check

- Status: COMPLETED
- Depends On: 2, 3
- Objective: Verify frontend types.
- Steps:
  1. Run the checker and resolve update-related failures without masking peer or type errors.
- Validation: `cmd.exe /c bun run type-check`.
- Notes: None.

### Task 6: Frontend tests

- Status: COMPLETED
- Depends On: 2, 3
- Objective: Verify frontend and desktop behavior under the migrated runtime.
- Steps:
  1. Run frontend and both clean and stateful local E2E suites with isolated scratch journals, including production-mode behavior and component integration; check journal create/unlock, edit/save, navigate, dialogs and timeline.
  2. Use `.agents/skills/tauri-agent-dev/SKILL.md` for real-app verification of idle, focus-loss and OS-lock paths using safe isolated triggers; verify the correct entry persists after reopening and no stale write occurs after lock. Do not lock or disturb the user's live session; record any trigger that cannot be safely exercised as unverified.
- Validation: `cmd.exe /c bun run test:run`; `cmd.exe /c bun run test:coverage`; `cmd.exe /c bun run test:e2e:local`; `cmd.exe /c bun run test:e2e:stateful`; `cmd.exe /c bun run build`.
- Notes: Desktop E2E is mandatory for dependency updates under the post-task checklist.

### Task 7: Cleanup and commit

- Status: COMPLETED
- Depends On: 3, 4, 5, 6, 9
- Objective: Remove temporary artifacts and prepare intended changes.
- Steps:
  1. Inspect the worktree and remove only task-created scratch artifacts, preserving user files.
  2. Update CHANGELOG.md as required by the post-task checklist; record no originating TODO.
  3. Keep the final plan state and all intended files ready for the final commit.
- Validation: `git diff --check`; `git status --short`.
- Notes: Keep plan and required generated artifacts.

### Task 8: Final verification

- Status: IN PROGRESS
- Depends On: 7
- Objective: Confirm checks and document limitations.
- Steps:
  1. Run applicable local pre-flight checks. Record the results and list pending hosted apt cold/warm, Nix, Flatpak, and other platform checks. Correct the Nix hash before committing the migration.
  2. Commit the coordinated migration and its verification records separately. Confirm the commit scope, push the branch to draft PR #407, and refresh the PR description.
- Validation: `git diff --check`; `git status --short --branch`; `git log -1 --stat`.
- Notes: Preserve pre-existing untracked files; a locally complete commit is not evidence that remote CI passed.

### Task 9: Lint

- Status: COMPLETED
- Depends On: 2, 3
- Objective: Verify frontend lint after migration.
- Steps:
  1. Run lint and address migration-related failures.
- Validation: `cmd.exe /c bun run lint`.
- Notes: Task 7 depends on this task despite its number.

## Project Gates

- Explicit approval of this revised plan is required before implementation, as requested by the user.
- Follow `docs/best-practices/POST_TASK_BEST_PRACTICES.md`; E2E is mandatory. Confirm migration safety under `.agents/skills/security-stance/SKILL.md`; no user journal may be used for destructive testing.
- Before configuring any third-party extension, framework or WebView behavior, inspect the installed/target source; halt and surface any plan contradiction per root `CLAUDE.md`.

## Pre-flight Checks

- [x] `cmd.exe /c bun run type-check`
- [x] `cmd.exe /c bun run lint` (26 warnings)
- [x] `cmd.exe /c bun run test:run` (1,383 passed)
- [x] `cmd.exe /c bun run test:coverage` (1,383 passed, 89.3% line coverage)
- [x] `cargo test --workspace --locked` (1,046 unit tests passed)
- [x] `cargo clippy --locked --workspace --all-targets -- -D warnings`
- [x] `cmd.exe /c bun run format:check`
- [x] `cargo fmt --all --check`
- [x] `cmd.exe /c bun run build`
- [x] Fresh release build via `bun run test:e2e:local`, then `bun run test:e2e --logLevel warn` on that binary (6/6 in a full clean rerun).
- [x] `bun run test:e2e:stateful` on a fresh data root (6/6, 2026-12-13). With data from earlier runs, `backup-restore` and `search` fail because WebdriverIO strict selectors match more than one row; the specs and the WebdriverIO version are the same on master.
- [x] `actionlint .github/workflows/codeql.yml .github/workflows/release.yml .github/workflows/nix.yml .github/workflows/ci.yml .github/workflows/benchmark.yml`
- [x] `cmd.exe /c bun run test:scripts` (99 passed) and `cmd.exe /c bun run check:test-runners` (145 tracked test files).

## Decision Log

### DEC-001 — Solid 2 requires migration

- Date: 2026-12-07
- Task: 1
- Decision: Pause before framework configuration; revise plan to cover the required compiler, renderer, removed APIs, and third-party compatibility.
- Rationale: Installed vite-plugin-solid supports Solid 1 only; Solid 2 removes solid-js/web, batch and createResource used by this app.

### DEC-002 — Solid 2 tooling requires newer packaging Node

- Date: 2026-12-07
- Task: 1
- Decision: Pause before dependency changes and surface the Node 20 packaging contradiction; Node 24 SDK branch 25.08 exists and is a candidate.
- Rationale: @solidjs/vite-plugin 3.0.1 declares Node >=22.12.0, while the approved plan and Flatpak manifest require Node 20; CI also installs the node20 SDK.

### DEC-003 — Work around baseline Edge driver extraction

- Date: 2026-12-07
- Task: 1
- Decision: Cache matching Edge WebDriver manually from Microsoft CDN before rerunning clean E2E.
- Rationale: The existing PowerShell Expand-Archive invocation failed due to an ExtractToDirectory overload error; cached version passes driver startup.

### DEC-004 — Solid 2 test plugin option

- Date: 2026-12-07
- Task: 2
- Decision: Replace the removed hot option with refresh false in the Vitest configuration.
- Rationale: The installed @solidjs/vite-plugin 3.0.1 rejects hot and explicitly identifies refresh false as its replacement.

### DEC-005 — Use fixed apt action patch

- Date: 2026-12-07
- Task: 4
- Decision: Apply the immutable v2.0.3 action commit instead of the PR v2.0.0 commit.
- Rationale: Upstream v2.0.2 fixes the exact dpkg maintainer environment failure in PR 401 and v2.0.3 retains that fix; verify both cold and warm cache runs after push.

### DEC-006 — Preserve title spellcheck attribute

- Date: 2026-12-07
- Task: 2
- Decision: Render explicit true or false strings for the title input spellcheck attribute.
- Rationale: The migrated renderer omitted spellcheck when given false; the existing regression test caught the behavior change.

### DEC-007 — Apply independent packaging configuration early

- Date: 2026-12-07
- Task: 3
- Decision: Update Node 24 SDK and CI job pins during Task 2; retain all Task 3 packaging and hash validations after the migration.
- Rationale: The packaging configuration can be edited independently while the source migration is in progress, but cannot be validated until final lockfiles exist.

### DEC-008 — Align native and JavaScript Tauri versions

- Date: 2026-12-08
- Task: 3
- Decision: Use Tauri 2.13 and the dialog plugin 2.9 on both sides of IPC, with Linux webkit2gtk 3.
- Rationale: The Tauri CLI refused to build npm API 2.13 with Rust 2.12. The dialog upgrade resolves the shared Linux native bindings.

### DEC-009 — Keep jest-dom 8 with an npm override

- Date: 2026-12-13
- Task: 8
- Decision: Keep @testing-library/jest-dom 8 and override the peer range of @solidjs/vite-plugin. Import the /vitest entry in the test setup and remove the local type shim.
- Rationale: jest-dom 8 is the version that supports Vitest 5. No @solidjs/vite-plugin release accepts 8 as its optional peer, so plain npm install failed with ERESOLVE. The plugin uses only the /vitest entry, which version 8 still has.

## Final Verification

The migration commit contains both JavaScript lockfiles, the Rust lockfile and the Nix dependency hash. The Nix prefetch source matched the `narHash` in `flake.lock`. An isolated npm install and frontend build on Node 24.23.0 passed.

Windows MSI and NSIS bundles were rebuilt. Clean Windows E2E passed all six specs. Stock stateful Windows E2E passed three of six specs because the restored 1,147-pixel viewport hid the responsive sidebar toggle that three specs expected. The stateful scratch journal and persistence flows passed all six specs with the fixed 800-pixel test viewport. The temporary diagnostic configuration was removed.

Frontend patch coverage was 94.6% against the 80% gate. Local Flatpak validation covered source completeness and the manifest rewrite. Linux and macOS package builds, the full Nix build, hosted stateful E2E, and cold/warm apt-cache runs require CI evidence before merge.

## Approval Gate

Approved by the user on 2026-12-07 for implementation, including the Node 24 packaging amendment. The subsequent handoff records approval for scoped commits and a push to draft PR #407.

## Plan Self-Check

2026-12-08: `python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-07-apply-dependency-prs-400-to-406-plan.md`:

```text
0 error(s), 0 warning(s)
```

## Execution Notes

- Run `plan-status.py <plan> brief` at session start and update statuses during execution.
- Record deviations before the next task and update Resume before stopping.
