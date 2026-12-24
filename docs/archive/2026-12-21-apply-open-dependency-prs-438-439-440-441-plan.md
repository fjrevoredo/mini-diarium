# Apply open dependency PRs 438 439 440 441

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: tracked (by user request)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:/Repos/mini-diarium`, branch `master`, worktree clean at `26683226` (`git status --short --branch`). Local `master` is 2 commits ahead of `origin/master` (`5a3a9c25`); both are unpushed docs commits and must remain untouched.
- Stack and versions that matter: Windows 11 host with PowerShell 5.1 agent shell. Run project commands through `cmd.exe /c ...`. Backend is a Cargo workspace at the repo root (`src-tauri/`, `crates/mini-diarium-core/`, `crates/mini-diarium-crypto/`), Tauri `2.13.0`. Frontend is SolidJS 2 + TypeScript + Vitest, with dual lockfiles `bun.lock` and `package-lock.json`. `actionlint` 1.7.12 is installed. WSL is available, but no Nix binary is installed on PATH or in a login shell (`wsl.exe -e bash -lc "command -v nix"` returns nothing).
- Exact commands:
  - Test (frontend): `cmd.exe /c bun run test:run`
  - Test (backend): `cmd.exe /c "cargo test --workspace"`
  - Test (local E2E): `cmd.exe /c bun run test:e2e:local`
  - Lint (frontend): `cmd.exe /c bun run lint`
  - Type-check: `cmd.exe /c bun run type-check`
  - Build (backend, release-like): `cmd.exe /c "cargo build -p mini-diarium --features custom-protocol"`
  - Build (frontend): `cmd.exe /c bun run build`
  - Actions lint: `cmd.exe /c actionlint <workflow files>`
  - Lockfiles: `cmd.exe /c bun install` then `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Open dependency PRs | #441 npm prod group (12 updates), #440 npm dev group (12 updates), #439 GitHub Actions group (7 updates), #438 Cargo lockfile-only group (8 updates), #423 Cargo manifest bump for `windows-sys` | `gh pr list --state open --json number,title,labels,headRefName` |
| Non-dependency PRs | #436 and #434 are release changelog automation PRs; out of scope | `gh pr list --state open --json number,title,labels` |
| Local npm versions | None of the #441/#440 bumps are applied yet: `@kobalte/core` `^2.0.0` (`package.json:86`), `@lucide/solid` `^1.88.0` (`package.json:87`), `@tiptap/*` `3.35.1` (`package.json:93`), `marked` `^18.3.0` (`package.json:106`), `@tauri-apps/cli` `~2.13.0` (`package.json:114`), `@playwright/test` `^1.65.0` (`package.json:139`) | `Select-String -Path package.json` and `gh pr diff 441`/`gh pr diff 440` |
| Existing lockfiles | `package-lock.json` root version is `0.10.1` and matches `package.json`; `bun.lock` lockfileVersion 1 exists | `Get-Content package-lock.json -TotalCount 12`; `Get-Content bun.lock -TotalCount 5` |
| PR #441/#440 CI failure cause | CI fails at `bun install --frozen-lockfile` with `error: lockfile had changes, but lockfile is frozen` because Dependabot only updates `package-lock.json` | `gh run view 50810705915 --log-failed` |
| Playwright CI pins | `key: playwright-chromium-1.65.1-${{ runner.os }}` (`.github/workflows/ci.yml:231`) and `bunx playwright@1.65.1 install --with-deps chromium` (`.github/workflows/ci.yml:238`); both comments require bumping alongside `@playwright/test` | `Select-String -Path .github/workflows/ci.yml -Pattern "playwright" -Context 2,2` |
| Cargo lock versions | `tauri` 2.13.0, `tauri-build` 2.8.0, `tauri-plugin-window-state` 2.5.0, `serde` 1.0.229, `rand` 0.10.4, `chrono` 0.4.45, `env_logger` 0.11.12, `sha2` 0.11.1 (`Cargo.lock`) | `Select-String -Path Cargo.lock -Pattern '^name = "(tauri|tauri-build|tauri-plugin-window-state|serde|rand|chrono|env_logger|sha2|windows-sys|windows-link|webview2-com)"$' -Context 0,2` |
| PR #438 scope | Only `Cargo.lock` changes (`+35 -126`); no `Cargo.toml` change. Full diff includes companion updates `tauri-codegen` 2.8.1, `tauri-macros` 2.8.1, `tauri-runtime` 2.13.1, `tauri-runtime-wry` 2.14.0, `tauri-utils` 2.11.1, `serde_core`/`serde_derive` 1.0.230 and removals `bs58`, `ref-cast`, `ref-cast-impl`, `schemars`, `softbuffer`. No `windows-*` or `webview2-com` package name/version pair changes (the removed `windows-sys 0.61.2` edge belongs to `softbuffer`) | `gh pr view 438 --json files`; `gh pr diff 438`; compare package `name`/`version` pairs |
| PR #440 Playwright resolution | PR lockfile resolves `@playwright/test` to 1.66.0; current CI pins are 1.65.1 | `gh pr diff 440 \| Select-String -Pattern 'node_modules/@playwright/test"' -Context 0,4` |
| PR #423 scope | Bumps `windows-sys` from `0.61` to `0.101` in both manifests (`src-tauri/Cargo.toml:106` and `crates/mini-diarium-core/Cargo.toml:59`); `Test (backend)` check fails | `gh pr view 423 --json files`; `gh api repos/fjrevoredo/mini-diarium/pulls/423/files`; `gh pr list --state open` status checks |
| PR #439 scope | 7 action pins across 8 workflow files; all patch/minor bumps; all PR checks green | `gh pr view 439 --json title,body,files`; `gh pr diff 439` |
| Nix hash | `npmDepsHash = "sha256-TzbG4SyynhNB7XNiB2hFRdVQWjaMfJC+ATMlL2WXfMg="` at `nix/package.nix:70`; local refresh method is `nix-portable` in WSL (`docs/NIX_WINDOWS_WSL.md`) | `Select-String -Path nix/package.nix -Pattern "npmDepsHash"`; `Get-Content docs/NIX_WINDOWS_WSL.md` |
| CHANGELOG convention | Dependency updates go under `## [Unreleased]` `### Internal` (`CHANGELOG.md:37`, `CHANGELOG.md:61`) | `Select-String -Path CHANGELOG.md -Pattern '^## \[Unreleased\]\|^### Internal'` |
| Plans are tracked | `docs/plans/` holds tracked plan files; prior dependency plans were archived after completion | `git ls-files docs/plans` |

```text
git ls-files docs/plans
docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md
docs/plans/2026-11-16-release-automation-plan.md
docs/plans/2026-12-18-atomic-config-writes-and-os-lock-flush-plan.md
```

### Hard constraints

1. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock`; let the package managers generate them. Mismatched or broken lockfiles fail CI `--frozen-lockfile` and Flatpak offline installs.
2. Both npm lockfiles and `npmDepsHash` must stay synchronized; a stale `npmDepsHash` fails the Nix workflow.
3. Keep lockstep families aligned: all nine `@tiptap/*` packages at `3.35.2`; `unocss`, `@unocss/reset`, and `@unocss/vite` at `^66.14.0`; the `vitest` family stays at `5.1.2`.
4. Move both Playwright CI pins in `.github/workflows/ci.yml` to the exact version resolved in the lockfiles; stale pins break the print-layout tests.
5. Do not apply #423 (`windows-sys`) — `windows`/`webview2-com`/`windows-sys` versions are tied to Tauri's transitive deps; mismatches cause type incompatibilities.
6. Commit with the user's git identity (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author. Do not push. Do not close or comment on PRs without explicit user approval. Preserve the 2 pre-existing unpushed docs commits.
7. Run npm/action commands through `cmd.exe /c ...`. Do not edit application source; if a gate forces a source edit, record a Decision Log entry and keep it scoped.
8. Treat #423 as rejected and record the disposition in the Decision Log and final report.

## Goal

Apply the four applicable open dependency PRs (#441, #440, #438, #439) with synchronized npm lockfiles, Playwright CI pins, refreshed `npmDepsHash` (or recorded Phase 5 follow-up), passing frontend/backend/action validations, and scoped local commits, while rejecting #423 under the runbook's Tauri coupling rule.

## Scope

- #441 and #440 npm manifest bumps in `package.json`, regenerated `bun.lock` and `package-lock.json`, both Playwright CI pins in `.github/workflows/ci.yml`, and `nix/package.nix` `npmDepsHash`.
- #438 Cargo lockfile-only updates in root `Cargo.lock`.
- #439 GitHub Actions pin updates in the 8 touched `.github/workflows/*.yml` files.
- `CHANGELOG.md` `### Internal` entry under `## [Unreleased]`.
- Plan record in `docs/plans/2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md`.

## Non-Goals

- Applying #423 or changing any `windows-*`/`webview2-com` version, or upgrading Tauri beyond the #438 lockfile patch.
- Pushing to `master`, merging/closing dependency PRs, or releasing.
- Changing Cargo manifests for #438 (lockfile-only procedure).
- Editing application source, website files, or unrelated `overrides`/scripts in `package.json`.

## Assumptions

- All #441/#440 bumps are minor or patch and do not conflict with each other; #438 and #439 contain no major bumps requiring release-note break review (verified from PR bodies/diffs).
- `Cargo.toml` does not need updates for #438; Dependabot's PR touches only `Cargo.lock`.
- Local E2E is included because the batch bumps `tauri` (`2.13.0` to `2.13.1`), `tauri-plugin-window-state` (`2.5.0` to `2.5.1`), and `@tauri-apps/cli` (`~2.13.0` to `~2.13.1`), and the post-task checklist requires local E2E for dependency updates.
- Local `npmDepsHash` refresh uses `nix-portable` per `docs/NIX_WINDOWS_WSL.md`; if it cannot run, the Nix CI follow-up (runbook Phase 5) is deferred until after the user pushes.

## Open Questions

None. There are no conflicting version bumps, no major npm/actions bumps, and #438 needs no manifest update; #423 is rejected by the runbook rule.

## Tasks

### Task 1: Apply npm manifest bumps and regenerate both lockfiles

- Status: COMPLETED
- Depends On: none
- Objective: Apply the 24 bumps from #441 and #440 to `package.json`, regenerate `bun.lock` and `package-lock.json` in sync, and update both Playwright CI pins to the resolved version.
- Steps:
  1. Edit only version strings in `package.json` (preserve order/format): #441 — `@kobalte/core` `^2.1.1`, `@lucide/solid` `^1.91.0`, all nine `@tiptap/*` packages `3.35.2`, `marked` `^18.4.1`. #440 — `@playwright/test` `^1.66.0`, `@tauri-apps/cli` `~2.13.1`, `@testing-library/user-event` `^14.6.15`, `@types/node` `^26.6.12`, `@unocss/reset` `^66.14.0`, `@unocss/vite` `^66.14.0`, `unocss` `^66.14.0`, `eslint` `^10.17.0`, `jsdom` `^31.3.0`, `prettier` `^3.10.3`, `typescript-eslint` `^8.75.0`, `vite` `^8.4.3`.
  2. Run `cmd.exe /c bun install`, then `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`. If `bun install` prints `incorrect peer dependency` for a split lockstep family, run `cmd.exe /c "bun update <packages>"`, restore any `package.json` range it rewrites, then rerun both commands. If `package-lock.json` has entries missing `resolved` or `integrity`, remove `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then rerun `cmd.exe /c bun install` (runbook gotcha).
  3. Read the resolved `@playwright/test` version from both lockfiles (PR lockfile resolves 1.66.0; use the local resolution) and update both `.github/workflows/ci.yml` pins (`playwright-chromium-<version>-${{ runner.os }}` at `.github/workflows/ci.yml:231` and `bunx playwright@<version> install --with-deps chromium` at `.github/workflows/ci.yml:238`) to that exact version. Confirm both pins match Bun's Playwright resolution.
  4. Verify lockfile health with deterministic checks: confirm `package.json`, `package-lock.json` root version, and `package-lock.json` `packages[""]` version agree; list every `node_modules/*` entry missing `resolved` or `integrity` and fail if the list is non-empty; check direct target versions and lockstep families (all nine `@tiptap/*` = 3.35.2, `unocss`/`@unocss/reset`/`@unocss/vite` = 66.14.0, `vitest`/`@vitest/ui`/`@vitest/coverage-v8` = 5.1.2, `@playwright/test` = resolved 1.66.0). Then run `cmd.exe /c bun install --frozen-lockfile` to prove `bun.lock` matches `package.json`.
- Validation: `node -e "const fs=require('fs');const p=JSON.parse(fs.readFileSync('package.json','utf8')),l=JSON.parse(fs.readFileSync('package-lock.json','utf8'));if(p.version!==l.version||p.version!==l.packages[''].version)throw new Error('version mismatch');const bad=Object.entries(l.packages).filter(([k,v])=>k.startsWith('node_modules/')&&(!v.resolved||!v.integrity));if(bad.length){console.error(bad.map(([k])=>k).join('\n'));process.exit(1)}console.log('ok')"` prints `ok`; Node/`Select-String` version checks show every target direct version and lockstep family in both lockfiles; `cmd.exe /c bun install --frozen-lockfile` exits 0; `git diff --stat` shows `package.json`, `bun.lock`, `package-lock.json`, `.github/workflows/ci.yml` (and `nix/package.nix` only after Task 2).
- Notes: Dependabot only touched `package-lock.json`; regenerate `bun.lock` locally. Do not edit lockfiles by hand. Do not commit in this task; Task 8 splits `.github/workflows/ci.yml` action-pin and Playwright-pin lines with partial staging.

### Task 2: Refresh npmDepsHash in nix/package.nix

- Status: COMPLETED
- Depends On: 1
- Objective: Set `nix/package.nix:70` `npmDepsHash` to the hash for the final `package-lock.json`, or record the exact post-push Nix follow-up if local Nix is unavailable.
- Steps:
  1. In WSL, `cd /mnt/d/Repos/mini-diarium` and follow `docs/NIX_WINDOWS_WSL.md`. Bare `nix` is not on PATH; always call `"$task_nix_dir/nix-portable"`:
     ```bash
     task_nix_dir=$(mktemp -d /tmp/fenmark-nix-XXXXXXXX)
     curl -fL --retry 2 -o "$task_nix_dir/nix-portable" \
       https://github.com/DavHau/nix-portable/releases/download/v012/nix-portable-x86_64
     chmod 700 "$task_nix_dir/nix-portable"
     export NP_LOCATION="$task_nix_dir/state"
     export NP_RUNTIME=proot
     "$task_nix_dir/nix-portable" nix run \
       --extra-experimental-features 'nix-command flakes' --option sandbox false \
       nixpkgs#prefetch-npm-deps -- package-lock.json
     ```
  2. Set `npmDepsHash` in `nix/package.nix` to the printed `sha256-...` value. If the command cannot run, record a Decision Log entry, leave `nix/package.nix` unchanged, and note the Phase 5 follow-up: after the user pushes, identify the failed Nix run for the pushed commit (`gh run list --workflow nix.yml --limit 10 --json databaseId,headSha,conclusion` and match `headSha`), read the `npmDepsHash is stale. Set it to sha256-...` annotation, set the hash, commit `chore(nix): refresh npmDepsHash`, push, and require the Nix workflow to pass after the follow-up.
  3. Remove only the temporary `nix-portable` directory created in this task if it is no longer needed (Task 9 verifies).
- Validation: `Select-String -Path nix/package.nix -Pattern "npmDepsHash"` shows the new hash and `git diff nix/package.nix` changes only that line; or, if deferred, the Decision Log entry records the exact Phase 5 follow-up and `nix/package.nix` stays unchanged.
- Notes: Do not copy an old hash from another lockfile. A successful prefetch is not a full Nix build; hosted Nix CI verifies the package after push. The Nix hash refresh is the only outlet for a recorded deferral; all other local gates must pass before the plan reaches `COMPLETED`.

### Task 3: Run type-check

- Status: COMPLETED
- Depends On: 1
- Objective: Verify frontend TypeScript types after the npm bumps.
- Steps:
  1. Run the type checker and resolve update-related failures without masking peer or type errors.
- Validation: `cmd.exe /c bun run type-check` exits 0.
- Notes: A `TS2322: Two different types with this name exist` error can mean a `@tiptap/*` split; re-check Task 1 lockstep versions before changing code.

### Task 4: Run lint

- Status: COMPLETED
- Depends On: 1
- Objective: Verify frontend lint after the npm bumps.
- Steps:
  1. Run lint and resolve update-related failures.
- Validation: `cmd.exe /c bun run lint` exits 0.
- Notes: Do not remove pre-existing lint warnings or edit unrelated source in this dependency batch.

### Task 5: Run frontend tests and local E2E

- Status: COMPLETED
- Depends On: 1, 6
- Objective: Verify frontend tests and the local desktop E2E lane after the npm and Cargo updates.
- Steps:
  1. Run `cmd.exe /c bun run test:run` and resolve update-related failures without masking them.
  2. Run `cmd.exe /c bun run test:e2e:local` with isolated scratch data. If the desktop driver fails for a host-level reason, record the exact limitation and do not claim E2E passed.
- Validation: `cmd.exe /c bun run test:run` exits 0; `cmd.exe /c bun run test:e2e:local` exits 0.
- Notes: Local E2E builds a release binary and runs the WebdriverIO suite; allow enough time. Runbook says E2E is out of scope for plain dependency bumps unless a Tauri API/plugin could affect IPC; this batch bumps the Tauri crate, its window-state plugin, and the Tauri CLI.

### Task 6: Apply Cargo lockfile-only updates and reject #423

- Status: COMPLETED
- Depends On: none
- Objective: Update root `Cargo.lock` to the 8 #438 targets while keeping `windows-*`/`webview2-com` versions unchanged, and record #423 as rejected.
- Steps:
  1. Confirm #438 files are only `Cargo.lock`; compare its full package `name`/`version` pairs and dependency edges with current `Cargo.lock`. Expected resolution includes companion updates beyond the eight headline packages and removals from Tauri 2.13.1 cleanup.
  2. Run `cmd.exe /c "cargo update -p <crate>@<current> --precise <to-version>"` for each headline #438 target, using the current locked version to select the package: `tauri@2.13.0` to `2.13.1`, `tauri-build@2.8.0` to `2.8.1`, `tauri-plugin-window-state@2.5.0` to `2.5.1`, `serde@1.0.229` to `1.0.230`, `rand@0.10.4` to `0.10.5`, `chrono@0.4.45` to `0.4.46`, `env_logger@0.11.12` to `0.11.13`, `sha2@0.11.1` to `0.11.3`. Update missing coupled companion versions from the PR diff with the same command form: `tauri-codegen@2.8.0` to `2.8.1`, `tauri-macros@2.8.0` to `2.8.1`, `tauri-runtime@2.13.0` to `2.13.1`, `tauri-runtime-wry@2.13.0` to `2.14.0`, `tauri-utils@2.11.0` to `2.11.1`, `serde_core@1.0.229` to `1.0.230`, `serde_derive@1.0.229` to `1.0.230`.
  3. Compare the full `git diff Cargo.lock` with #438's lockfile diff, including transitive changes. Check Windows/WebView package name/version pairs separately from dependency edges: list every `[[package]]` name/version pair whose name starts with `windows` or is `webview2-com` in both lockfiles; no such name/version pair may be added, removed, or changed (dependency-edge changes such as removing `softbuffer`'s `windows-sys 0.61.2` edge are allowed). If the fresh resolution changes any such name/version pair, abort the update and follow the runbook gotcha: test #438's exact lockfile diff in a scratch copy of the base, re-resolve approved manifest changes there, check the combined Windows/WebView diff, and run `cargo metadata --locked --format-version 1 --no-deps`; only use that resolution if the guard and tests/build pass. Never hand-edit lockfile entries.
  4. Confirm #423 is not applied: `git diff -- src-tauri/Cargo.toml crates/mini-diarium-core/Cargo.toml` stays empty and `windows-sys` stays `0.61` in both manifests (`src-tauri/Cargo.toml:106`, `crates/mini-diarium-core/Cargo.toml:59`). Record #423 as rejected in the Decision Log and final report; do not close the PR without user approval.
  5. Run `cmd.exe /c "cargo metadata --locked --format-version 1 --no-deps"`, `cmd.exe /c "cargo test --workspace"`, and `cmd.exe /c "cargo build -p mini-diarium --features custom-protocol"`.
- Validation: `cmd.exe /c "cargo metadata --locked --format-version 1 --no-deps"` exits 0; `cmd.exe /c "cargo test --workspace"` exits 0; `cmd.exe /c "cargo build -p mini-diarium --features custom-protocol"` exits 0; `git diff --stat` shows only `Cargo.lock`; `git diff Cargo.lock` matches #438's full expected version changes (including companion transitive updates and removals) with no `windows-*`/`webview2-com` package name/version pair changes; manifest diff is empty.
- Notes: Lockfile-only procedure. Expected full resolution includes `tauri-codegen` 2.8.1, `tauri-macros` 2.8.1, `tauri-runtime` 2.13.1, `tauri-runtime-wry` 2.14.0, `tauri-utils` 2.11.1, `serde_core`/`serde_derive` 1.0.230, and removals `bs58`, `ref-cast`, `ref-cast-impl`, `schemars`, `softbuffer`. Commit scope is `Cargo.lock` only.

### Task 7: Apply GitHub Actions pin bumps

- Status: COMPLETED
- Depends On: none
- Objective: Apply the 7 action pin updates from #439 across the 8 touched workflow files.
- Steps:
  1. Confirm #439 files are only under `.github/workflows/` and its bumps are patch/minor: `Swatinem/rust-cache` SHA, `awalsh128/cache-apt-pkgs-action` 2.0.3 to 2.0.4, `actions/setup-node` 7.1.0 to 7.2.0, `github/codeql-action/init` and `analyze` 4.39.5 to 4.39.6, `cachix/install-nix-action` 32.1.0 to 32.1.1, `softprops/action-gh-release` 3.0.5 to 3.0.6.
  2. Apply each exact SHA/version replacement from `gh pr diff 439` to `.github/workflows/benchmark.yml`, `ci.yml`, `codeql.yml`, `flathub-publish.yml`, `msstore-publish.yml`, `nix.yml`, `release.yml`, and `winget-publish.yml`. Preserve comments and indentation.
  3. Validate each changed workflow with `cmd.exe /c actionlint`.
  4. Sanity-check `gh workflow view ci.yml --yaml` parses without error (this reads the remote workflow; it does not prove unpushed local content).
- Validation: `cmd.exe /c actionlint .github/workflows/benchmark.yml .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/flathub-publish.yml .github/workflows/msstore-publish.yml .github/workflows/nix.yml .github/workflows/release.yml .github/workflows/winget-publish.yml` exits 0; `git diff --stat` shows only files under `.github/workflows/`.
- Notes: No major-version bump needs a breaking-change review. `.github/workflows/ci.yml` is shared with the Playwright pin change in Task 1; do not commit in this task — Task 8 splits the shared file's action-pin and Playwright-pin lines with partial staging.

### Task 8: Update CHANGELOG and create scoped dependency commits

- Status: COMPLETED
- Depends On: 2, 3, 4, 5, 6, 7
- Objective: Add the changelog entry and create one scoped commit per dependency ecosystem with the user's identity, without pushing.
- Steps:
  1. Add a bullet under `## [Unreleased]` `### Internal` in `CHANGELOG.md` describing the dependency updates: npm prod/dev groups (#440, #441), Cargo lockfile group (#438), GitHub Actions group (#439), Playwright CI pin sync, and the `npmDepsHash` refresh or deferred Phase 5 note. Follow the existing changelog prose style.
  2. Stage only intended files and create scoped commits with `GIT_AUTHOR_NAME`/`GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_NAME`/`GIT_COMMITTER_EMAIL` set to the user's identity (no LLM author, no co-author, no push). Because Task 1 and Task 7 both edit `.github/workflows/ci.yml`, use partial staging (`git add -p .github/workflows/ci.yml` or a temporary index) so the npm commit receives only the Playwright pin lines and the Actions commit receives only the action-pin lines. Inspect `git diff --cached` before each commit:
     - npm commit: `package.json`, `bun.lock`, `package-lock.json`, Playwright pin lines in `.github/workflows/ci.yml`, and `nix/package.nix` if Task 2 refreshed it. Message: `Dependency Update: bump npm prod and dev groups (#440, #441)`.
     - Cargo commit: `Cargo.lock` only. Message: `Dependency Update: bump Rust minor-and-patch group (#438)`.
     - Actions commit: action pin lines in the changed `.github/workflows/*.yml` files (including the action lines in `ci.yml`). Message: `Dependency Update: bump GitHub Actions group (#439)`.
     - Changelog may be included in the relevant dependency commits or one final docs commit; do not mix unrelated files.
  3. Do not commit the plan file yet; Task 10 commits it after marking `COMPLETED`.
- Validation: `git diff --check 26683226..HEAD`; `git status --short` shows no unintended files; `git log --stat -4` shows intended files per commit; `git diff 26683226..HEAD -- src-tauri/Cargo.toml crates/mini-diarium-core/Cargo.toml` is empty; inspect each commit's files with `git show --stat <commit>`.
- Notes: Preserve the 2 pre-existing unpushed docs commits and any user files. Partial staging of `.github/workflows/ci.yml` is the required path for scoped commits; never stage both pin groups in one commit.

### Task 9: Cleanup intermediate artifacts

- Status: COMPLETED
- Depends On: 8
- Objective: Remove artifacts created only to support implementation and confirm the final worktree.
- Steps:
  1. Remove only temporary artifacts created in Task 2 (the WSL `nix-portable` temporary directory if still present) and any scratch E2E data created for validation.
  2. Inspect `git status --short` and `git diff --stat`; keep intended final changes, maintainable tests, generated lockfiles, and user files.
- Validation: `git status --short` shows only the untracked plan file (if not yet committed) and no scratch artifacts; `git diff --stat` shows no unexpected files.
- Notes: Do not delete user-owned files or the pre-existing unpushed docs commits.

### Task 10: Final verification

- Status: COMPLETED
- Depends On: 9
- Objective: Run the full pre-flight checklist, record results, mark the plan complete, and commit the plan file separately.
- Steps:
  1. Run every item in `## Pre-flight Checks`. All local gates must pass before marking the plan `COMPLETED`; if a local gate fails, keep the plan `IN PROGRESS` or mark it `BLOCKED` with the reason and do not mark tasks complete.
  2. Confirm #423 is untouched and the Decision Log records its rejection; confirm any deferred `npmDepsHash` Phase 5 follow-up is recorded with the pushed commit's failed Nix run and the requirement that the Nix workflow pass after the follow-up. The runbook-authorized Nix deferral is recorded separately and is the only permitted pending follow-up.
  3. Verify committed changes with the base commit `26683226`: `git diff --check 26683226..HEAD`, `git diff --stat 26683226..HEAD`, and manifest/scope checks from that base.
  4. Mark all task statuses and `Plan Status` as `COMPLETED` with `plan-status.py` only when local gates pass; rerun `check-plan.py`; commit the plan file in a separate docs commit (project convention) and do not mix it with dependency commits.
  5. Confirm the final worktree is clean except intended commits; do not push.
- Validation: every local `## Pre-flight Checks` item passes (no recorded blocker for local gates); the Nix deferral, if any, is recorded per Task 2; `git diff --check 26683226..HEAD` passes; `git status --short --branch` shows only unpushed local commits; `git log --oneline -5` shows scoped dependency commits and the plan commit.
- Notes: Hosted CI, Nix, Flatpak, and remote E2E verification remain pending until the user pushes; do not claim remote checks passed. A plan status of `COMPLETED` with a failed local gate or an unchecked local task is invalid.

## Project Gates

- Follow `.agents/skills/runbooks/skills/apply-dependency-prs/ENTRY.md` and the matching `procedures/npm.md`, `procedures/cargo.md`, and `procedures/actions.md`.
- Post-task checklist (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`): dependency-update scope requires full test suite, type-check, lint, formatting checks, backend clippy/rustfmt, and local E2E; add a `### Internal` changelog entry.
- Commit contract: user identity only, no LLM author, no co-author, no push.
- Do not close or comment on dependency PRs without explicit user approval; Dependabot handles superseded PRs.
- Run npm/action commands through `cmd.exe /c ...`; cargo runs bare from the repo root with `--workspace`.

## Pre-flight Checks

- [x] `cmd.exe /c bun run type-check`
- [x] `cmd.exe /c bun run lint`
- [x] `cmd.exe /c bun run format:check`
- [x] `cmd.exe /c bun run test:run`
- [x] `cmd.exe /c bun run test:e2e:local`
- [x] `cmd.exe /c bun install --frozen-lockfile`
- [x] `cmd.exe /c "cargo test --workspace"`
- [x] `cmd.exe /c "cargo clippy --workspace --all-targets -- -D warnings"`
- [x] `cmd.exe /c "cargo fmt --all --check"`
- [x] `cmd.exe /c "cargo build -p mini-diarium --features custom-protocol"`
- [x] `cmd.exe /c "cargo metadata --locked --format-version 1 --no-deps"`
- [x] `cmd.exe /c actionlint .github/workflows/benchmark.yml .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/flathub-publish.yml .github/workflows/msstore-publish.yml .github/workflows/nix.yml .github/workflows/release.yml .github/workflows/winget-publish.yml`
- [x] `node -e "const fs=require('fs');const p=JSON.parse(fs.readFileSync('package.json','utf8')),l=JSON.parse(fs.readFileSync('package-lock.json','utf8'));if(p.version!==l.version||p.version!==l.packages[''].version)throw new Error('version mismatch');const bad=Object.entries(l.packages).filter(([k,v])=>k.startsWith('node_modules/')&&(!v.resolved||!v.integrity));if(bad.length){console.error(bad.map(([k])=>k).join('\n'));process.exit(1)}console.log('ok')"` prints `ok`
- [x] Lockfile target-version checks pass in both lockfiles, including all lockstep families and Playwright CI pins
- [x] `git diff --check 26683226..HEAD`
- [x] `git diff --stat 26683226..HEAD -- src-tauri/Cargo.toml crates/mini-diarium-core/Cargo.toml` is empty
- [x] `git status --short --branch`

## Decision Log

### DEC-001 — Reject PR #423 (windows-sys)

- Date: 2026-12-21
- Task: 6
- Decision: Do not apply #423; keep `windows-sys` at `0.61` in both manifests and `Cargo.lock` until a Tauri upgrade dictates the version.
- Rationale: `windows-*` and `webview2-com` versions are tied to Tauri's transitive dependencies; the runbook cross-cutting gotcha says reject these PRs. #423 also has a failing `Test (backend)` check.

Entries for execution deviations, deferrals, or problems are added here before moving to the next task.

### DEC-002 — Use PR #438 exact lockfile

- Date: 2026-12-21
- Task: 6
- Decision: Fresh cargo update -p commands resolved the headline crates but changed windows-sys dependency edges for dirs-sys, errno, gio-sys, rustix, tempfile, and winapi-util from 0.61.2 to 0.59.0 and downgraded tempfile's getrandom from 0.4.3 to 0.3.4. I restored Cargo.lock from PR #438 head 3688dac0, whose base matches the current lockfile, instead of the fresh resolution.
- Rationale: Runbook gotcha: a fresh resolution can differ from Dependabot's and must not introduce non-additive windows-* churn. PR #438's own diff has no prohibited windows-*/webview2-com package name/version or edge changes, and its base Cargo.lock matches HEAD.

## Final Verification

Task 10 runs the complete pre-flight checklist, and all local gates pass. `package.json`, `bun.lock`, and `package-lock.json` agree on all 24 bumped npm packages (local in-range resolutions: `@lucide/solid` 1.94.0, `marked` 18.4.2, `@playwright/test` 1.66.1, `typescript-eslint` 8.76.0, `vite` 8.4.5); all nine `@tiptap/*` packages are `3.35.2`; `.github/workflows/ci.yml` Playwright pins match the resolved `@playwright/test` 1.66.1; `bun install --frozen-lockfile` passes; `package-lock.json` has no entry missing `resolved`/`integrity` and root version parity passes; `nix/package.nix` has the new `npmDepsHash` `sha256-gzqQd0MQQe0R8Y2a3cMOiok0TOUT2Dny5XQ1/o1ZRdc=` refreshed locally via `nix-portable`; `Cargo.lock` matches #438's exact lockfile with no `windows-*`/`webview2-com` package name/version changes and no new dependency-edge changes; all 8 touched workflows pass `actionlint`; frontend type-check/lint/format/tests pass (136 files / 1597 tests); local E2E passes 8/8 spec files; workspace backend tests pass 398 app + 681 core + 57 crypto, with clippy, rustfmt, custom-protocol build, and locked metadata passing; scoped commits `01387ef2`, `628d6a74`, `3482a9bd`, `e1f5a7c5` exist locally with no push, verified from base `26683226`. Remote CI remains pending until the user pushes. PR #423 stays untouched and rejected under the Tauri coupling rule.

## Approval Gate

Approved by the user on 2026-12-21.

## Plan Self-Check

```text
$ python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-12-21

The initial `W001` warning cleared once the plan file was added to the Git index for its completion commit.

## Execution Notes

- Update task status before starting and after validation using `.agents/skills/manual-planning/scripts/plan-status.py`.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry before starting the next task whenever execution diverges from this plan, an unplanned problem is found, or a validation is deferred.
