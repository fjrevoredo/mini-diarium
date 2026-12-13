# Apply Dependabot dependency PRs 362-373

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, clean at `623f04f` ("chore(release): clear latest changelog after v0.8.0 (#369)").
- Worktree state: clean. `git status --porcelain` prints nothing. `docs/plans/` is excluded locally through `.git/info/exclude:18`, so this plan stays untracked and must never be staged.
- Tooling verified in this shell: bun `1.4.2`, npm `11.19.0`, node `24.21.0`, cargo `1.95.0`, rustc `1.95.0`, Python `3.13.4`, actionlint `1.7.12`. `nix` is NOT installed (`Get-Command nix` returns nothing).
- Exact commands:
  - Type check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Unit tests: `cmd.exe /c bun run test:run`
  - Playwright print-layout tests: `cmd.exe /c bun run test:print`
  - Frontend production bundle: `cmd.exe /c bun run build`
  - Rust tests: `cargo test --workspace`
  - Rust release-like build: `cargo build -p mini-diarium --features custom-protocol`
  - Workflow lint: `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/nix.yml .github/workflows/flathub-publish.yml"`
  - E2E (builds the binary, then runs WebdriverIO): `cmd.exe /c bun run test:e2e:local`
  - Lockfile installs: `cmd.exe /c bun install` and `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`

### Incoming PRs (verified with `gh`)

| PR | Head branch | Labels | Ecosystem path | Updates (from → to) |
| --- | --- | --- | --- | --- |
| #373 | `dependabot/npm_and_yarn/prod-dependencies-f8d67a701c` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `@tauri-apps/plugin-dialog` `^2.8.2`→`^2.8.4`; nine `@tiptap/*` `3.32.0`→`3.32.2`; `browserslist` `^4.29.4`→`^4.29.5`; `lucide-solid` `^1.55.0`→`^1.66.0`; `marked` `^18.1.0`→`^18.1.2`; `solid-js` `^1.9.17`→`^1.9.18` |
| #371 | `dependabot/npm_and_yarn/dev-dependencies-e2e42d68fe` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `@types/node` `^26.6.5`→`^26.6.6`; `@unocss/reset`, `@unocss/vite`, `unocss` `^66.11.0`→`^66.12.0`; `eslint` `^10.13.0`→`^10.14.0`; `typescript-eslint` `^8.71.1`→`^8.72.1`; `vite` `^8.3.3`→`^8.3.5`; `vite-plugin-solid` `^2.11.13`→`^2.11.15` |
| #368 | `dependabot/npm_and_yarn/seroval-1.6.12` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `seroval` `1.6.9`→`1.6.12`. Touches `package-lock.json` only; `seroval` is transitive (no `package.json` entry) |
| #372 | `dependabot/cargo/minor-and-patch-4920725d99` | `dependencies`, `rust` | cargo, `Cargo.lock` only → Lockfile-Only Procedure (`procedures/cargo.md`) | `tauri` `2.12.4`→`2.12.5`; `tauri-plugin-dialog` `2.8.3`→`2.8.4`; `tauri-build` `2.7.3`→`2.7.4`; `log` `0.4.34`→`0.4.35`; `rhai` `1.26.1`→`1.27.0` |
| #367 | `dependabot/cargo/rusqlite-0.41.0` | `dependencies`, `rust` | cargo Manifest Bump (`procedures/cargo.md`) | `rusqlite` `0.40`→`0.41` in `crates/mini-diarium-core/Cargo.toml:38` (`0.40.2`→`0.41.0` resolved) |
| #364 | `dependabot/github_actions/cachix/install-nix-action-31.11.3` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `cachix/install-nix-action` SHA `448cde73`→`75c75c31`, comment stays `# v31` (`.github/workflows/nix.yml:37`) |
| #363 | `dependabot/github_actions/actions/setup-python-7.1.0` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `actions/setup-python` `v7.0.0`→`v7.1.0` (`.github/workflows/flathub-publish.yml:54`) |
| #362 | `dependabot/github_actions/Swatinem/rust-cache-c8037a86` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `Swatinem/rust-cache` SHA `f0d9c388`→`c8037a86`, comment stays `# v2` (5 sites: `benchmark.yml:29`; `ci.yml:40,142,358,434`) |

- None of the eight is applied yet. Evidence: `package.json:74,76-84,85,89,90,91` still carry the `#373` from-versions; `package.json:101-103,111,117-120` still carry the `#371` from-versions; both lockfiles still resolve `seroval` 1.6.9 (`bun.lock:1655`, `package-lock.json:12080-12083`); `Cargo.lock:2599-2600,3723-3724,4397-4398,4448-4449,4528-4529` still carry `log` 0.4.34, `rhai` 1.26.1, `tauri` 2.12.4, `tauri-build` 2.7.3, `tauri-plugin-dialog` 2.8.3; `Cargo.lock:3762-3763` still `rusqlite` 0.40.2; `.github/workflows/nix.yml:37`, `flathub-publish.yml:54`, and the five `rust-cache` sites still carry the old pins.
- No overlap: no package is targeted by two PRs at different versions. `seroval` is bumped indirectly by `#373`'s `solid-js` range as well as by `#368`, but both land on 1.6.12 (see the registry-targets table).
- No MAJOR bump in this batch. `rusqlite` 0.40→0.41 is a pre-1.0 breaking-semver minor; the release notes were read and the only API changes that could touch this repo are `Statement::column_names`/`columns` returning iterators (not used), `zeroblob` taking `u64` (only the SQL function is used, `restore_entries.rs:1087`), and MSRV 1.88 (local rustc is 1.95.0). The actions bumps are patch/minor; `cachix/install-nix-action` 31.11.3 is a security certificate refresh, `actions/setup-python` 7.1.0 adds optional `mirror` inputs, and `Swatinem/rust-cache` moves inside v2.

### npm registry targets (checked with `npm view <pkg> version`)

Caret ranges in `#373` and `#371` are applied as authored, so bun and npm resolve them to the newest in-range version, not necessarily the exact version Dependabot named.

| Package | Manifest range after this plan | Expected resolution |
| --- | --- | --- |
| `@tauri-apps/plugin-dialog` | `^2.8.4` | 2.8.4 (latest) |
| nine `@tiptap/*` | exact `3.32.2` (see Open Question 1) | 3.32.2 |
| `browserslist` | `^4.29.5` | 4.29.5 (latest) |
| `lucide-solid` | `^1.66.0` | 1.70.0 (latest in range) |
| `marked` | `^18.1.2` | 18.1.3 (latest in range) |
| `solid-js` | `^1.9.18` | 1.9.18 (latest) |
| `@types/node` | `^26.6.6` | 26.6.6 (latest) |
| `@unocss/reset`, `@unocss/vite`, `unocss` | `^66.12.0` | 66.12.0 (latest) |
| `eslint` | `^10.14.0` | 10.14.0 (latest) |
| `typescript-eslint` | `^8.72.1` | 8.72.1 (latest) |
| `vite` | `^8.3.5` | 8.3.7 (latest in range) |
| `vite-plugin-solid` | `^2.11.15` | 2.11.15 (latest) |
| `seroval` (transitive, `#368`) | not in `package.json`; `solid-js` 1.9.18 declares `seroval ~1.6.11` | 1.6.12 (highest 1.6.x published) |

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Dual npm lockfiles | `bun.lock` + `package-lock.json` must both be regenerated and committed together | root `CLAUDE.md` "Updating Dependencies (npm/bun)"; `procedures/npm.md` |
| Dependabot never touches `bun.lock` | `bun install` regenerates it locally | `procedures/npm.md` Gotchas |
| CI installs with `bun install --frozen-lockfile` | a stale `bun.lock` fails every CI job | `Select-String -Path .github/workflows/ci.yml -Pattern 'frozen-lockfile'` → lines 53, 155, 379, 448, 600 |
| npm command needs `--legacy-peer-deps` | `eslint-plugin-solid` peers on `eslint@^9`, the project uses `eslint@10` | `procedures/npm.md` Gotchas |
| Local `package-lock.json` is healthy at HEAD | 982 `node_modules/*` entries, 982 with `resolved` + `integrity`, no `node_modules/puppeteer`, root version `0.8.0` | `node -e` completeness count |
| Flatpak validates lockfile integrity | it greps for `"resolved"`/`"integrity"` before `npm ci --offline` | `.github/workflows/flathub-publish.yml:155,162` |
| `@tiptap/*` must resolve as one version | a split family duplicates `Node`/`Mark`/`Editor` types and fails with `TS2322` | `procedures/npm.md` Gotchas; probe below |
| An exact pin plus caret siblings splits the family | probe: `"@tiptap/extension-text-style": "3.32.2"` with the other eight at `^3.32.2` resolved eight at 3.33.0 and printed `warn: incorrect peer dependency "@tiptap/core@3.33.0"` and `warn: incorrect peer dependency "@tiptap/extension-text-style@3.32.2"` | `bun install` in `D:\Repos\scratch\tiptap-probe`; probe removed during cleanup |
| Pinning all nine clears the warning | probe: all nine at exact `3.32.2` resolved every package at 3.32.2 with no peer warning | same probe, second run |
| All nine `@tiptap` targets exist on the registry | `npm view <pkg>@3.32.2 version` returned 3.32.2 for all nine | `npm view` |
| `seroval`'s 1.6.x range tops out at the `#368` target | `npm view seroval versions` lists 1.6.12 as the highest 1.6.x | `npm view` |
| No Playwright bump in this batch | `@playwright/test` stays `^1.64.1`, so `ci.yml:165,172` must NOT change | PR diffs; `Select-String -Path .github/workflows/ci.yml -Pattern '1\.64\.1'` |
| `Cargo.lock` is committed at the repo root | one lockfile for the three workspace crates | root `CLAUDE.md` "Execution Environment" |
| No `windows` / `webview2-com` crate changes in `#372` | the PR's `Cargo.lock` diff moves `windows-sys` 0.60.2→0.61.2, `windows-targets`/arch crates, `rfd` 0.16.0→0.17.2, and drops the duplicate `png` 0.17.16; no `windows` or `webview2-com` package version changes | `gh api …/272/files` patch inspection |
| `rfd` is not a direct dependency | no manifest declares it and no source uses `rfd::` | `Select-String` over the three manifests and `src-tauri/src` |
| actionlint is clean at HEAD | `actionlint` 1.7.12 is installed at `C:\Users\Francisco\AppData\Local\Microsoft\WinGet\Links\actionlint.exe` | `Get-Command actionlint` |
| npmDepsHash follows `package-lock.json` | `nix/package.nix:63` holds `sha256-Igxhzrg/h80mztOEH46bWWqV77w2IYxE2y0kQTEG4h0=`; Windows cannot recompute it | `procedures/npm.md` Phase 3 step 4 / Phase 5; `nix` absent |
| CHANGELOG has no unreleased block | newest block is `## [0.8.0] - 02-11-2026` directly under `# Versions` | `Get-Content CHANGELOG.md -TotalCount 45` |
| Git identity | `Francisco J. Revoredo <fjrevoredo@gmail.com>` | `git config user.name` / `user.email` |

### Hard constraints

1. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock` — hand edits desynchronise the two npm lockfiles and break the Flatpak `npm ci --offline` path.
2. Keep the nine `@tiptap/*` packages on one exact version — a split family produces duplicate `Node`/`Mark`/`Editor` types and `TS2322` errors, and leaves a peer-invalid lockfile pair.
3. Do not touch the Playwright CI pins at `.github/workflows/ci.yml:165,172` — this batch does not bump `@playwright/test`, and an unrelated pin change makes CI restore the wrong browser revision.
4. Never run `git add -A` or `git commit` without a pathspec — the plan file is untracked and any user scratch file must not enter a dependency commit.
5. Use the user's git identity, no LLM author and no co-author trailer. Do not push; the runbook leaves pushing to the user.
6. If `cargo update` produces a non-additive change to any `windows` or `webview2-com` package version, abort and surface it — Tauri's transitive crates own those types, and a mismatch fails compilation.
7. The regenerated `package-lock.json` must keep `resolved` + `integrity` on every `node_modules/*` entry and must not gain `node_modules/puppeteer` — the Flatpak build installs with scripts enabled, so a Puppeteer entry would download Chromium inside the sandbox.
8. `npmDepsHash` cannot be refreshed on Windows; after the user pushes, the Nix CI job prints the new hash and a follow-up commit applies it (runbook Phase 5).
9. `rusqlite` stays a core-crate-only dependency — do not add it to `src-tauri/Cargo.toml`, which deliberately reaches the database through the `mini-diarium-core` façade.

## Goal

Integrate the eight open Dependabot PRs (#362, #363, #364, #367, #368, #371, #372, #373) into the local `master` worktree: apply the npm manifest ranges and regenerate both npm lockfiles, move the rusqlite manifest pin and refresh the Cargo lockfile for both cargo PRs, bump the three GitHub Actions pins, validate all three ecosystems including the local E2E lane, and record the batch in the CHANGELOG with scoped commits. No push.

## Scope

- npm bumps from `#371`, `#373`, and the transitive `#368` resolution in `package.json`, `bun.lock`, and `package-lock.json`.
- Cargo lockfile-only bump from `#372` in the repo-root `Cargo.lock`, with no manifest change.
- `rusqlite` `0.41` manifest bump from `#367` in `crates/mini-diarium-core/Cargo.toml` plus the matching `Cargo.lock` update.
- Three GitHub Actions pins in `.github/workflows/nix.yml`, `.github/workflows/flathub-publish.yml`, `.github/workflows/benchmark.yml`, and `.github/workflows/ci.yml`.
- One `### Internal` CHANGELOG bullet in a new `## [0.8.1] - Unreleased` block.
- Four local commits: npm (3 files), cargo (`Cargo.lock` plus one manifest), actions (4 files), changelog.

## Non-Goals

- Pushing, merging, closing, or commenting on the Dependabot PRs.
- Editing `nix/package.nix` `npmDepsHash` (Windows host; see Hard constraint 8).
- Any change to `@playwright/test` or the Playwright CI pins.
- Any Cargo manifest change other than `rusqlite` in `crates/mini-diarium-core/Cargo.toml`; `tauri`, `tauri-build`, `tauri-plugin-dialog`, `log`, and `rhai` stay on their current manifest ranges.
- Touching application source, `website/docs-src/`, or unrelated lockfile entries outside the semver ranges these PRs cover.

## Assumptions

- The registry versions listed above stay available, so `bun install` and `npm install --package-lock-only` resolve the targets and `bun install --frozen-lockfile` stays satisfiable.
- `bun install` and `npm install --package-lock-only` may refresh other in-range packages; that is expected. Any drift is recorded in the Decision Log.
- The regenerated `package-lock.json` will not be byte-identical to Dependabot's, because Dependabot regenerates from its own npm run and does not use `--legacy-peer-deps`. The local regeneration is authoritative (`procedures/npm.md` Phase 1 step 2: ignore lockfile hunks).
- `#372`'s `rfd` 0.16→0.17 and `windows-sys` 0.60→0.61 moves are transitive consequences of the Tauri family patch bump and stay out of our code; no `windows`/`webview2-com` interface crate moves.
- `rusqlite` 0.41 compiles against the existing core-crate code, because the changed APIs are not used and the local MSRV exceeds 1.88.
- The local E2E lane completes on this machine (the same lane passed for the #351-#353 and #356-#359 batches).

## Open Questions

1. **How should the `@tiptap/*` family be pinned?** `#373` asks for `3.32.2` and keeps `@tiptap/extension-text-style` as an exact pin while the other eight carry carets. The registry now has 3.33.0, so applying that verbatim resolves eight packages to 3.33.0 and one to 3.32.2, which the runbook forbids for this monorepo.
   - Resolved: the user chose to pin all nine `@tiptap/*` packages to exact `3.32.2`. The probe confirmed that form resolves cleanly with no peer warnings. The eight caret entries therefore become exact pins in this change.

## Tasks

### Task 1: Apply npm version bumps

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches the union of PR `#371` and PR `#373` version strings, with the `@tiptap/*` family resolved per Open Question 1, and no other edits.
- Steps:
  1. In `dependencies`: set `@tauri-apps/plugin-dialog` to `^2.8.4` (`package.json:74`).
  2. Set all nine `@tiptap/*` entries (`package.json:76-84`) to exact `3.32.2`, as answered in Open Question 1. `@tiptap/extension-text-style` already uses the exact form; the other eight lose their caret.
  3. Set `browserslist` to `^4.29.5` (`package.json:85`), `lucide-solid` to `^1.66.0` (`:89`), `marked` to `^18.1.2` (`:90`), and `solid-js` to `^1.9.18` (`:91`).
  4. In `devDependencies`: set `@types/node` to `^26.6.6` (`package.json:101`), `@unocss/reset` and `@unocss/vite` to `^66.12.0` (`:102-103`), `eslint` to `^10.14.0` (`:111`), `typescript-eslint` to `^8.72.1` (`:117`), `unocss` to `^66.12.0` (`:118`), `vite` to `^8.3.5` (`:119`), and `vite-plugin-solid` to `^2.11.15` (`:120`).
  5. Leave `@tauri-apps/plugin-opener`, `@tauri-apps/api`, `@tauri-apps/cli`, `@eslint/js`, `@vitest/*`, `@wdio/*`, `@playwright/test`, `undici`, `overrides`, scripts, key order, and formatting untouched. `seroval` has no `package.json` entry.
- Validation:
  - `git diff --numstat -- package.json` prints `22	22	package.json` (14 lines from `#373`, 8 from `#371`).
  - `Select-String -Path package.json -Pattern '"@tauri-apps/plugin-dialog": "\^2\.8\.4"','"browserslist": "\^4\.29\.5"','"lucide-solid": "\^1\.66\.0"','"marked": "\^18\.1\.2"','"solid-js": "\^1\.9\.18"','"@types/node": "\^26\.6\.6"','"eslint": "\^10\.14\.0"','"typescript-eslint": "\^8\.72\.1"','"vite": "\^8\.3\.5"','"vite-plugin-solid": "\^2\.11\.15"'` returns one match per pattern.
  - `Select-String -Path package.json -Pattern '"@tiptap/[a-z-]+": "3\.32\.2"'` returns nine matches (the exact family form).
  - `Select-String -Path package.json -Pattern '"@playwright/test": "\^1\.64\.1"','"@eslint/js": "\^10\.0\.1"','"@tauri-apps/plugin-opener": "~2\.7\.0"'` still returns one match per pattern.
  - `Select-String -Path package.json -Pattern '"@tiptap/core": "\^3\.32\.0"','"eslint": "\^10\.13\.0"','"vite": "\^8\.3\.3"'` returns nothing (no-match exits 1 — that exit code is the PASS condition).
- Notes: Only version strings and the family pin form change. `@playwright/test` is deliberately untouched, so CI pins stay put (Hard constraint 3).

### Task 2: Regenerate both lockfiles

- Status: COMPLETED
- Depends On: 1
- Objective: `bun.lock` and `package-lock.json` resolve the new manifest ranges, including `seroval` 1.6.12 from `#368`, and agree with each other.
- Steps:
  1. Run `cmd.exe /c bun install`.
  2. Read the output. Any `warn: incorrect peer dependency` line is a stop condition; diagnose before continuing (runbook Phase 4 step 1).
  3. Run `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`.
  4. Do not edit either lockfile by hand.
- Validation: both commands exit 0; `bun install` prints no `incorrect peer dependency` warning; `git diff --stat` lists `package.json`, `bun.lock`, and `package-lock.json` and nothing else.
- Notes: `--package-lock-only` keeps `node_modules/` untouched in the common case; `--legacy-peer-deps` is mandatory. `seroval` moves as a side effect of `solid-js` 1.9.18 declaring `seroval ~1.6.11`; no `package.json` edit targets it.

### Task 3: Verify lockfile contents and Flatpak integrity

- Status: COMPLETED
- Depends On: 2
- Objective: Both lockfiles resolve every bumped package as expected, the `@tiptap` family is unified, `package-lock.json` keeps complete integrity metadata, and no Puppeteer entry appears.
- Steps:
  1. Print the resolved versions:
     ```bash
     node -e "const l=require('./package-lock.json'); ['@tiptap/core','@tiptap/extension-text-style','seroval','@tauri-apps/plugin-dialog','browserslist','lucide-solid','marked','solid-js','@types/node','eslint','typescript-eslint','vite','vite-plugin-solid','unocss','@unocss/reset'].forEach(p=>console.log(p, l.packages['node_modules/'+p] && l.packages['node_modules/'+p].version))"
     ```
  2. Assert every `@tiptap/*` entry reports the same version, `seroval` reports 1.6.12, and each other package reports the version in the registry-targets table (or a newer in-range version recorded in the Decision Log).
  3. Grep `bun.lock` for the same resolutions, for example `Select-String -Path bun.lock -Pattern '"@tiptap/core@3.32.2"','"seroval@1.6.12"' -SimpleMatch`.
  4. Confirm the root `"version"` in `package-lock.json` is `0.8.0`, matching `package.json`.
  5. Run the completeness and Puppeteer checks:
     ```bash
     node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(nm.length+' entries, '+c.length+' with resolved+integrity');console.log('puppeteer present:', !!l.packages['node_modules/puppeteer'])"
     ```
- Validation: step 2 assertions hold; step 3 finds the expected entries in `bun.lock`; the two counts in step 5 are equal and `puppeteer present: false`. If any entry lacks `resolved`/`integrity`, delete `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then `cmd.exe /c bun install`, and repeat.
- Notes: The completeness check protects the Flatpak `npm ci --offline` build. If a lockstep family such as `vitest`/`@vitest/coverage-v8` splits, run `cmd.exe /c "bun update <packages>"`, restore any `package.json` range it rewrites, and rerun both lockfile commands.

### Task 4: Apply the Cargo lockfile-only bump

- Status: COMPLETED
- Depends On: none
- Objective: `Cargo.lock` resolves `tauri` 2.12.5, `tauri-plugin-dialog` 2.8.4, `tauri-build` 2.7.4, `log` 0.4.35, and `rhai` 1.27.0 without touching any manifest, and the workspace tests pass.
- Steps:
  1. From the repo root, run `cargo update -p tauri@2.12.5`.
  2. Run `cargo update -p tauri-build@2.7.4`, `cargo update -p tauri-plugin-dialog@2.8.4`, `cargo update -p log@0.4.35`, and `cargo update -p rhai@1.27.0`.
  3. Inspect `git diff Cargo.lock`. Expect the five version/checksum changes plus their transitive consequences (`rfd` 0.16.0→0.17.2, `windows-sys` 0.60.2→0.61.2, deduplicated `png`). Stop if any `windows` or `webview2-com` package version changes (Hard constraint 6).
  4. Run `cargo test --workspace`.
  5. Run `cargo build -p mini-diarium --features custom-protocol`.
- Validation:
  - The update commands exit 0.
  - `Select-String -Path Cargo.lock -Pattern '^name = "(tauri|tauri-build|tauri-plugin-dialog|log|rhai)"$' -Context 0,1` shows 2.12.5, 2.7.4, 2.8.4, 0.4.35, and 1.27.0 respectively.
  - `git diff --stat` shows only `Cargo.lock`.
  - No `windows` or `webview2-com` package gains or changes a version.
  - `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` exit 0.
- Notes: PR `#372` touches `Cargo.lock` only, so this is the runbook's Lockfile-Only Procedure. The resulting diff will be larger than five entries because the Tauri patch families move their own dependencies; record any extra crate in the Decision Log rather than pinning it back.

### Task 5: Apply the rusqlite manifest bump

- Status: COMPLETED
- Depends On: none
- Objective: `crates/mini-diarium-core/Cargo.toml` requires `rusqlite` `0.41`, `Cargo.lock` resolves 0.41.0, and the workspace still builds and tests cleanly.
- Steps:
  1. Change `crates/mini-diarium-core/Cargo.toml:38` from `rusqlite = { version = "0.40", features = ["bundled"] }` to `rusqlite = { version = "0.41", features = ["bundled"] }`. Keep the feature list and formatting.
  2. Run `cargo update -p rusqlite`.
  3. Inspect `git diff Cargo.lock` for the `rusqlite` 0.40.2→0.41.0 change and for any unexpected `windows`/`webview2-com` move.
  4. Run `cargo test --workspace`.
  5. Run `cargo build -p mini-diarium --features custom-protocol`.
- Validation:
  - `git diff --numstat -- crates/mini-diarium-core/Cargo.toml` prints `1	1	crates/mini-diarium-core/Cargo.toml`.
  - `Select-String -Path crates/mini-diarium-core/Cargo.toml -Pattern 'rusqlite = \{ version = "0.41"'` returns one match, and the `"0.40"` form returns nothing.
  - `Select-String -Path Cargo.lock -Pattern 'name = "rusqlite"' -Context 0,2` shows `version = "0.41.1"` (the manifest range `0.41` allows the newer patch; DEC-002).
  - `cargo test --workspace` and `cargo build -p mini-diarium --features custom-protocol` exit 0.
  - `src-tauri/Cargo.toml` still has no `rusqlite` entry (Hard constraint 9).
- Notes: PR `#367` is the Manifest Bump Procedure. `rusqlite` 0.41 lowers the MSRV to 1.88 and bumps bundled SQLite to 3.54.0; local rustc is 1.95.0, so no toolchain change is needed. If `cargo build` fails on a rusqlite API change, fix the call site rather than pinning back.

### Task 6: Apply the GitHub Actions pin bumps

- Status: COMPLETED
- Depends On: none
- Objective: All three action pins match the PR diffs and every touched workflow lints cleanly.
- Steps:
  1. `.github/workflows/nix.yml:37`: replace `cachix/install-nix-action@448cde739abec1eaf0646249e3d25bb8d9bc7702 # v31` with `cachix/install-nix-action@75c75c31ebece974e48ebc36b4ad125bd97bd97b # v31`.
  2. `.github/workflows/flathub-publish.yml:54`: replace `actions/setup-python@v7.0.0` with `actions/setup-python@v7.1.0`.
  3. Replace `Swatinem/rust-cache@f0d9c3887740aee45f6153b24b3a6b815192ec16 # v2` with `Swatinem/rust-cache@c8037a86dde8214a8310e9f54a8fc61ab362aa31 # v2` at all five sites: `.github/workflows/benchmark.yml:29`, `.github/workflows/ci.yml:40`, `:142`, `:358`, `:434`.
  4. Keep every `with:` block, comment, and surrounding line unchanged.
  5. Run `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/nix.yml .github/workflows/flathub-publish.yml"`.
- Validation:
  - `Select-String -Path .github/workflows/nix.yml -Pattern '75c75c31ebece974e48ebc36b4ad125bd97bd97b'` returns one match, and `448cde739abec1eaf0646249e3d25bb8d9bc7702` returns nothing.
  - `Select-String -Path .github/workflows/flathub-publish.yml -Pattern 'setup-python@v7\.1\.0'` returns one match.
  - `Select-String -Path .github/workflows/*.yml -Pattern 'c8037a86dde8214a8310e9f54a8fc61ab362aa31'` returns five matches, and `f0d9c3887740aee45f6153b24b3a6b815192ec16` returns nothing.
  - `git diff --numstat -- .github/workflows` prints `1	1` for each of `nix.yml`, `flathub-publish.yml`, `benchmark.yml`, and `5	5` for `ci.yml`.
  - `actionlint` exits 0.
- Notes: All three are patch/minor moves with no input or runner changes. `gh workflow view` can re-check the pushed YAML only after the user pushes; it is not a pre-push gate here.

### Task 7: Run the JS validation suite

- Status: COMPLETED
- Depends On: 2
- Objective: The frontend type-checks, lints, and passes its unit tests with the new dependency set, proving the `@tiptap` family and the `vite`/`unocss`/`eslint` bumps.
- Steps:
  1. Run `cmd.exe /c bun run type-check`.
  2. Run `cmd.exe /c bun run lint`.
  3. Run `cmd.exe /c bun run test:run`.
- Validation: all three commands exit 0. Record the lint warning count and the Vitest file/test counts.
- Notes: A `TS2322: Two different types with this name exist` failure means the `@tiptap` family split; re-check Task 3 rather than loosening types. A `test:run` failure is the abort condition for the `vite`/`eslint` bumps.

### Task 8: Run the Rust build and the local E2E suite

- Status: COMPLETED
- Depends On: 2, 4, 5
- Objective: A production-like build with the updated crate set succeeds, and the full WebdriverIO suite passes against it.
- Steps:
  1. Run `cmd.exe /c bun run build`.
  2. Run `cmd.exe /c bun run test:e2e:local` (builds the release binary via `bun run tauri build`, then runs the clean-mode suite; expect several minutes).
  3. If the run fails, decide whether the cause is dependency-related before changing any test, and record the finding in the Decision Log.
- Validation: `cmd.exe /c bun run build` exits 0; the E2E script prints `✔ E2E tests passed` with 0 failing tests.
- Notes: The repo rule runs the local lane for dependency-update scope (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`). This batch moves `rusqlite` across a breaking 0.x minor, so Task 5's Rust checks plus this lane are the proof.

### Task 9: Add the CHANGELOG entry and create scoped commits

- Status: COMPLETED
- Depends On: 3, 6, 7, 8
- Objective: The batch is recorded under a new `## [0.8.1] - Unreleased` block and the work is split into scoped commits.
- Steps:
  1. Add `## [0.8.1] - Unreleased` directly below `# Versions` in `CHANGELOG.md`, with one `### Internal` bullet naming Dependabot `#362`, `#363`, `#364`, `#367`, `#368`, `#371`, `#372`, `#373` and summarizing the npm, cargo, and actions bumps. Follow `docs/best-practices/WRITING_STYLE.md` (no em dashes as connectors).
  2. Confirm `git config user.name` / `user.email`; export `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` for the commits.
  3. Commit 1, npm: `git commit -m "Dependency Update: bump npm and bun dependencies (#368, #371, #373)" -m "<resolved versions summary>. Regenerates both lockfiles. nix/package.nix npmDepsHash refresh omitted (Linux+Nix only); the Nix CI workflow prints the new hash after push." -- package.json bun.lock package-lock.json`.
  4. Commit 2, cargo: `git commit -m "Dependency Update: bump rusqlite to 0.41 and Cargo.lock dependencies (#367, #372)" -m "rusqlite 0.41.0 in the core crate; tauri 2.12.5, tauri-build 2.7.4, tauri-plugin-dialog 2.8.4, log 0.4.35, rhai 1.27.0 in the lockfile." -- crates/mini-diarium-core/Cargo.toml Cargo.lock`.
  5. Commit 3, actions: `git commit -m "Dependency Update: bump GitHub Actions pins (#362, #363, #364)" -- .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/nix.yml .github/workflows/flathub-publish.yml`.
  6. Commit 4, changelog: `git commit -m "docs(changelog): record dependency updates #362-#373" -- CHANGELOG.md`.
  7. Do not stage the plan file or any scratch file.
- Validation: `git log --oneline -4` shows the four commits; `git show --stat --format=%s HEAD~4..HEAD` shows exactly 3 files, 2 files, 4 files, and 1 file; `git status --porcelain` prints nothing.
- Notes: The pre-commit hook formats staged `src/**` and `src-tauri/**` files only. Commit 2 stages `crates/mini-diarium-core/Cargo.toml`, which is outside that glob, so run `cargo fmt --check` if any Rust file changes during a fix.

### Task 10: Cleanup Intermediate Artifacts and Final Verification

- Status: COMPLETED
- Depends On: 9
- Objective: Remove artifacts created only to support implementation, then validate the integrated change.
- Steps:
  1. Remove `D:\Repos\scratch\tiptap-probe` (the throwaway lockstep probe) and any PR diff captures under `$env:TEMP` (`pr372.patch`).
  2. Inspect `git status --short`; confirm it prints nothing (the plan file stays invisible because `docs/plans/` is locally excluded).
  3. Keep maintainable tests, fixtures, docs, and generated files that are part of the repository contract.
  4. Run every item in `## Pre-flight Checks`, then confirm each decisive signal in `## Final Verification`.
  5. Fix failures and rerun until verification passes, or record the blocker.
- Validation: `git diff --stat` is empty and `git status --porcelain` prints nothing after the four commits; every pre-flight command exits 0.
- Notes: Do not remove user-provided files or archive the plan unless the user asks. The `npmDepsHash` follow-up stays deferred until after the user pushes (Hard constraint 8).

## Project Gates

- **Post-task checklist, dependency-update scope**: full test suite + type-check + lint are mandatory (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:20`).
- **E2E rule**: a dependency-update scope runs `cmd.exe /c bun run test:e2e:local` locally (`docs/best-practices/POST_TASK_BEST_PRACTICES.md:31-37`); Task 8 satisfies it.
- **Command wrappers**: project commands run via `cmd.exe /c ...`; `cargo` runs bare from the repo root. Backend tests must use `--workspace`.
- **Commit contract**: `Dependency Update: <short-summary>` for dependency commits; user identity (no LLM author, no co-author); no push (`procedures/npm.md` Phase 4 step 6).
- **Commit scoping**: one ecosystem per commit; always commit with explicit pathspecs (Hard constraint 4).
- **CHANGELOG**: required; one `### Internal` entry in a new `## [0.8.1] - Unreleased` block, because `CHANGELOG.md` currently starts its version list at `## [0.8.0] - 02-11-2026`.
- **Dual lockfiles**: `bun.lock` and `package-lock.json` are committed in the same change set (root `CLAUDE.md`).
- **`@tiptap` lockstep**: all nine packages must resolve to one version (`procedures/npm.md` Gotchas).
- **Playwright pins**: `.github/workflows/ci.yml:165,172` must stay at `1.64.1` (Hard constraint 3).
- **npmDepsHash**: deferred until after the user pushes (Windows host; runbook Phase 5).
- **Formatting hooks**: `.githooks/pre-commit` formats staged `src/**` and `src-tauri/**` files only; do not bypass it.
- **Coverage/CRAP gates**: unaffected (no source lines change).
- **Docs**: no user-facing behavior changes, so no `website/docs-src/` update is required.

## Pre-flight Checks

Run before the plan may reach `COMPLETED`. This is a named checklist of this project's actual
commands, distinct from per-task validation: per-task validation proves one task worked, these
prove the repository as a whole is in a shippable state.

- [x] `cmd.exe /c bun run type-check` (exit 0, no diagnostics; re-run after the commits)
- [x] `cmd.exe /c bun run lint` (0 errors, 7 pre-existing complexity warnings; re-run after the commits)
- [x] `cmd.exe /c bun run test:run` (118 files, 1319 tests, run against the final dependency tree)
- [x] `cmd.exe /c bun run test:print` (1 passed, 2.3 s)
- [x] `cmd.exe /c bun run build` (exit 0, built in 13.67 s)
- [x] `cargo test --workspace` (321 core + 595 app + 42 crypto, 0 failed)
- [x] `cargo build -p mini-diarium --features custom-protocol` (exit 0)
- [x] `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/nix.yml .github/workflows/flathub-publish.yml"` (exit 0; re-run after the commits)
- [x] `cmd.exe /c bun run test:e2e:local` (6/6 spec files, 100% completed)
- [x] `git status --porcelain` prints nothing

The heavy suites (unit, print-layout, build, Rust, E2E) ran against the final dependency tree before the commits; only `CHANGELOG.md` changed afterwards. The fast gates were re-run on the committed tree.

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what the plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

### DEC-001 — `#372` pulls transitive churn beyond the five named crates

- Date: 2026-11-09
- Task: 4
- Decision: `Cargo.lock` accepts the transitive changes that come with the Tauri patch family: `ico` 0.5.0→0.6.0, `rfd` 0.16.0→0.17.2, `tauri-codegen`/`tauri-macros` 2.7.3→2.7.4, `rhai_codegen` 3.2.0→3.3.0, new `castaway` 0.2.4 and `compact_str` 0.10.0, removal of the unused duplicate `png` 0.17.16, and removal of the `windows-sys` 0.60.2 subtree that `rfd` 0.16 used.
- Rationale: `cargo update -p tauri --precise 2.12.5` and `-p tauri-plugin-dialog --precise 2.8.4` resolve their own newer dependencies, so those crates move with the parents. The resulting `Cargo.lock` stat is `54	115`, identical to Dependabot's `#372` diff. The `windows` crate stays at 0.62.2 and `webview2-com` at 0.39.1 in both lockfiles, so the Tauri type-unification risk behind Hard constraint 6 does not apply; only an old `windows-sys` copy disappears with the `rfd` upgrade. `cargo test --workspace` (321 + 595 + 42 passing) and `cargo build -p mini-diarium --features custom-protocol` both pass.

### DEC-002 — `rusqlite` resolves to 0.41.1, not the PR's 0.41.0

- Date: 2026-11-09
- Task: 5
- Decision: `crates/mini-diarium-core/Cargo.toml` requires `rusqlite = "0.41"`, and `cargo update -p rusqlite` resolved 0.41.1 with `libsqlite3-sys` 0.39.1.
- Rationale: the runbook's Manifest Bump Procedure regenerates the lockfile with `cargo update -p <crate>` and does not pass `--precise`, so the newest in-range patch wins. 0.41.1 sits in the same semver range as `#367`'s 0.41.0 and matches how earlier batches accepted in-range resolutions. No source change was needed: the changed rusqlite APIs are unused and `cargo test --workspace` (321 + 595 + 42 passing) plus `cargo build -p mini-diarium --features custom-protocol` both pass.

### DEC-003 — `npmDepsHash` refreshed after the push, from the Nix CI annotation

- Date: 2026-11-09
- Task: 10 (post-push follow-up, runbook Phase 5)
- Decision: The first pushed batch failed the Nix job with `npmDepsHash is stale. Set it to sha256-Nr1GAK6Ha/u5oAfTkF5sth8fVdsWeDJwgwrpGLO77jw=`. `nix/package.nix:63` now carries that hash and the change ships as the separate commit `chore(nix): refresh npmDepsHash` (`cce85a3`).
- Rationale: the hash depends on the new `package-lock.json`, and `nix` is not installed on this Windows host, so the runbook defers it to the CI annotation. Keeping it as a separate commit preserves the one-ecosystem-per-commit rule. The first push's CI, Benchmarks, and CodeQL runs all passed, so the Nix hash was the only failure.

## Final Verification

The end-to-end check is Task 10 with the full `## Pre-flight Checks` list. The decisive signals are:
both lockfiles list all nine `@tiptap/*` packages at one version and `seroval` 1.6.12;
`package-lock.json` keeps `resolved` + `integrity` on every entry and has no Puppeteer entry;
`Cargo.lock` lists `rusqlite` 0.41.1, `tauri` 2.12.5, `tauri-build` 2.7.4,
`tauri-plugin-dialog` 2.8.4, `log` 0.4.35, and `rhai` 1.27.0 with no `windows`/`webview2-com`
version change; the four workflows pin `Swatinem/rust-cache@c8037a86`, `cachix/install-nix-action@75c75c31`,
and `actions/setup-python@v7.1.0`; the unit, print-layout, build, Rust, and E2E suites pass;
and the worktree is clean apart from the locally excluded plan file.

## Approval Gate

Approved by the user on 2026-11-09.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" "docs/plans/2026-11-09-apply-dependabot-dependency-prs-362-373-plan.md" --dir docs/plans
0 error(s), 0 warning(s)
```

Run: 2026-11-09 (re-run after every status change; final run after Task 10 closed)

## Execution Notes

- Update task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
