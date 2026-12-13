# Apply Dependabot dependency PRs 376-380

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`, clean worktree at `770bed5` ("docs: record release automation progress"). `git status --porcelain` prints nothing at plan time.
- Worktree state: clean. `docs/plans/` is locally excluded through `.git/info/exclude`, so this plan stays untracked and must never be staged.
- Tooling verified in this shell: bun 1.4.2, npm 11.19.0, node **v24.21.0**, actionlint 1.7.12 (`C:\Users\Francisco\AppData\Local\Microsoft\WinGet\Links\actionlint.exe`). `nix` is NOT installed.
- Exact commands:
  - Type check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Unit tests: `cmd.exe /c bun run test:run`
  - Playwright print-layout tests: `cmd.exe /c bun run test:print`
  - Frontend production bundle: `cmd.exe /c bun run build`
  - Rust tests: `cargo test --workspace`
  - Workflow lint: `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/release.yml"`
  - E2E (builds the binary, then runs WebdriverIO): `cmd.exe /c bun run test:e2e:local`
  - Lockfile installs: `cmd.exe /c bun install` and `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`
  - Lockstep families: `cmd.exe /c "bun update vitest @vitest/ui @vitest/coverage-v8"` and `cmd.exe /c "bun update @wdio/cli @wdio/local-runner @wdio/mocha-framework @wdio/spec-reporter @wdio/types webdriverio"`

### Incoming PRs (verified with `gh`)

| PR | Head branch | Labels | Ecosystem path | Updates (from → to) |
| --- | --- | --- | --- | --- |
| #379 | `dependabot/npm_and_yarn/prod-dependencies-ee19375684` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | Nine `@tiptap/*` packages, exact `3.32.2` → exact `3.33.0` (`package.json:80-88`) |
| #380 | `dependabot/npm_and_yarn/dev-dependencies-1679b2885f` | `dependencies`, `javascript` | npm (`procedures/npm.md`) | `@mermaid-js/mermaid-cli` `12.0.0`→`12.2.0`; `@testing-library/user-event` `^14.6.8`→`^14.6.9`; `@vitest/coverage-v8` `^5.0.4`→`^5.1.0`; `@wdio/cli`, `@wdio/local-runner`, `@wdio/mocha-framework`, `@wdio/spec-reporter` `^10.1.0`→`^10.2.0`; `eslint-plugin-solid` `^0.18.1`→`^0.19.0`; `jsdom` `^30.1.3`→`^31.0.0`; `typescript-eslint` `^8.72.1`→`^8.72.2`; `@playwright/test` `^1.64.1`→`^1.65.0`; `undici` `^8.12.1`→`^8.12.4` |
| #377 | `dependabot/github_actions/Swatinem/rust-cache-eedcf2fb1c22f010a0eb66b92f378c110977f266` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `Swatinem/rust-cache` SHA `c8037a86dde8214a8310e9f54a8fc61ab362aa31` → `eedcf2fb1c22f010a0eb66b92f378c110977f266`, comment stays `# v2`; 5 sites: `benchmark.yml:29`, `ci.yml:40,142,359,435` |
| #376 | `dependabot/github_actions/softprops/action-gh-release-3.0.4` | `dependencies`, `github_actions` | actions (`procedures/actions.md`) | `softprops/action-gh-release` SHA `efb35369e0ad2afab669f228072c1b0d510eae64` → `8a0cd651e5b2365bd640854a3fa5dfc70e4875f3`, comment stays `# v3`; 2 sites: `release.yml:73,310` |

- None of the four is applied yet. Evidence: `package.json:80-88` still carries `3.32.2`; `package.json:99,103,108,110-113,116,118,121,127,128` still carry the `#380` from-versions; the five `rust-cache` sites and two `action-gh-release` sites still carry the old SHAs.
- No overlap: no package is targeted by two PRs at different versions.
- `#380` names 16 updates but only 12 change a `package.json` range. `@vitest/ui` (`^5.0.2`), `vitest` (`^5.0.0`), `webdriverio` (`^10.0.0`) and `@wdio/types` (`^10.0.0`) already allow the new patch/minor, so a plain `bun install` keeps their locked versions. Task 2 forces them with `bun update` so the lockfiles reach 5.1.0 / 10.2.0.

### npm registry targets

| Package | Manifest range after this plan | Expected resolution |
| --- | --- | --- |
| nine `@tiptap/*` | exact `3.33.0` | 3.33.0 |
| `@mermaid-js/mermaid-cli` | `12.2.0` (exact) | 12.2.0 |
| `@testing-library/user-event` | `^14.6.9` | 14.6.9 or newer in range |
| `@vitest/coverage-v8`, `vitest`, `@vitest/ui` | `^5.1.0`, `^5.0.0`, `^5.0.2` | all three at 5.1.0 (lockstep, forced by `bun update`) |
| five `@wdio/*` + `webdriverio` | four at `^10.2.0`, two unchanged ranges | all six at 10.2.0 (lockstep, forced by `bun update`) |
| `eslint-plugin-solid` | `^0.19.0` | 0.19.0 or newer in range |
| `jsdom` | `^31.0.0` | 31.0.0 or newer in range |
| `typescript-eslint` | `^8.72.2` | 8.72.2 or newer in range |
| `@playwright/test` | `^1.65.0` | 1.65.0 or newer in range |
| `undici` | `^8.12.4` | 8.12.4 or newer in range |

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Dual npm lockfiles | `bun.lock` + `package-lock.json` must both be regenerated and committed together | root `CLAUDE.md` "Updating Dependencies (npm/bun)"; `procedures/npm.md` |
| Dependabot never touches `bun.lock` | `bun install` regenerates it locally | `procedures/npm.md` Gotchas |
| `@tiptap/*` must resolve as one exact version | a split family duplicates `Node`/`Mark`/`Editor` types and fails with `TS2322` | `procedures/npm.md` Gotchas; the manifest already pins all nine exactly |
| Playwright CI pins must follow `@playwright/test` | `ci.yml:165` cache key and `ci.yml:172` install pin both say `1.64.1`; a lag restores the wrong browser revision | `Select-String -Path .github/workflows/ci.yml -Pattern 'playwright-chromium-|bunx playwright@'` |
| `npmDepsHash` follows `package-lock.json` | `nix/package.nix:63` holds `sha256-jOQeffNZfGxG8CnbXZwSR2/1DmWodvW1il9GxtKHv6k=`; Windows cannot recompute it | `procedures/npm.md` Phase 3 step 4 / Phase 5; `nix` absent |
| Root project version | `package.json` and `package-lock.json` both say `0.8.1` | `package.json:3`; `package-lock.json:3` |
| Git identity | `Francisco J. Revoredo <fjrevoredo@gmail.com>` | `git config user.name` / `user.email` |
| CHANGELOG has no unreleased block | newest block follows the `## [X.Y.Z]` template near the top of the file | `Get-Content CHANGELOG.md -TotalCount 25` |
| actionlint is clean at HEAD | version 1.7.12 installed and on PATH | `actionlint -version` |
| jsdom 31 is a MAJOR bump | v31 replaces the CSS/edit engine, changes the optional canvas backend to `@napi-rs/canvas`, and pauses HTML parsing at blocking scripts | upstream `jsdom/jsdom` v31.0.0 release notes |
| eslint-plugin-solid 0.19 adds rules | `solid/validate-jsx-nesting` is an **error in `recommended`**; the project spreads `solid.configs['flat/typescript'].rules` | upstream release notes; `eslint.config.js:14` |
| `@wdio/cli` 10.2.0 engines | `>=22.23.4 <23 || >=24.22.1 <25 || >=26.12.1`; local node is **v24.21.0** | `npm view @wdio/cli@10.2.0 engines` |
| CI E2E job node | the `e2e` job uses `oven-sh/setup-bun` only and inherits the runner's node | `.github/workflows/ci.yml:556-616` |

### Hard constraints

1. Never hand-edit `bun.lock` or `package-lock.json` — hand edits desynchronise the two npm lockfiles and break the Flatpak `npm ci --offline` path.
2. Keep the nine `@tiptap/*` packages on one exact version — a split family produces duplicate `Node`/`Mark`/`Editor` types and `TS2322` errors.
3. Keep `vitest`, `@vitest/ui`, and `@vitest/coverage-v8` on one version, and all five `@wdio/*` packages plus `webdriverio` on one version — a split family leaves a peer-invalid lockfile pair.
4. Bump `.github/workflows/ci.yml:165,172` from `1.64.1` to `1.65.0` in the same change set as `@playwright/test` — otherwise CI restores or installs the wrong Chromium revision.
5. Never run `git add -A` or `git commit` without a pathspec — the plan file is untracked and must not enter a dependency commit.
6. Use the user's git identity, no LLM author and no co-author trailer.
7. The regenerated `package-lock.json` must keep `resolved` + `integrity` on every `node_modules/*` entry — the Flatpak build skips entries without them and then `npm ci --offline` fails.
8. `npmDepsHash` cannot be refreshed on Windows; after the push, the Nix CI job prints the new hash and Task 10 applies it as a follow-up commit (runbook Phase 5).

## Goal

Integrate the four open Dependabot PRs (#376, #377, #379, #380) into `master`: apply the npm manifest ranges and regenerate both npm lockfiles, bump the two GitHub Actions pins plus the Playwright CI pins, validate the frontend and backend, record the batch in the CHANGELOG, create scoped commits with the user's identity, push to `master`, apply the Nix `npmDepsHash` follow-up, and confirm Dependabot auto-closes the four PRs.

## Scope

- npm bumps from `#379` and `#380` in `package.json`, `bun.lock`, and `package-lock.json`.
- The `@playwright/test` `1.65.0` CI pin sync in `.github/workflows/ci.yml`.
- Two GitHub Actions SHA bumps in `.github/workflows/benchmark.yml`, `ci.yml`, and `release.yml`.
- One `### Internal` CHANGELOG bullet.
- Three commits (npm, CI pins, changelog) plus one `chore(nix)` follow-up commit after the Nix CI hash is known.
- Local Node upgraded to v24.22.1 through NVM for Windows, required by `@wdio/cli` 10.2.0.
- Push to `master` and confirmation that Dependabot closes the four PRs.

## Non-Goals

- Any Cargo manifest or `Cargo.lock` change; the batch has no Rust PR.
- Any application source change beyond what lint or tests force (a genuine `solid/validate-jsx-nesting` finding may require a JSX fix).
- Touching unrelated dependencies, `overrides`, scripts, key order, or formatting in `package.json`.
- Creating a release tag or touching any other release workflow; only the STORE/CI pins named above move.
- Hand-closing the four Dependabot PRs; Dependabot closes them itself once `master` no longer needs the bump.

## Assumptions

- The registry versions above stay available, so the installs resolve the targets and `bun install --frozen-lockfile` stays satisfiable.
- `bun install`/`bun update` and `npm install --package-lock-only` may refresh other in-range packages; that is expected and is recorded in the Decision Log.
- The regenerated `package-lock.json` will not be byte-identical to Dependabot's, because Dependabot does not use `--legacy-peer-deps`. The local regeneration is authoritative (`procedures/npm.md` Phase 1 step 2).
- jsdom 31's CSS and parsing changes do not break the Vitest suite; the suite is the proof.
- eslint-plugin-solid 0.19.0 does not report a `validate-jsx-nesting` error on the existing JSX; if it does, the offending nesting is a real bug and is fixed in source.
- Node v24.22.1 can be installed and activated with NVM for Windows (`nvm install 24.22.1`, `nvm use 24.22.1`) without breaking the other projects on this machine, and it satisfies every other engine range in the tree.

## Open Questions

1. **Should the work stop at local commits, or must the change reach `master` so Dependabot closes the four PRs?**
   - Resolved: the user chose to commit and push to `master`, then confirm Dependabot auto-closes #376, #377, #379, and #380.
2. **How should the local Node engine gap be handled?**
   - Resolved: the user chose to upgrade the local Node to v24.22.1 with NVM for Windows before the E2E lane, then run the full E2E lane.

## Tasks

### Task 1: Apply the npm manifest bumps

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches the union of PR `#379` and PR `#380` version strings, with no other edits.
- Steps:
  1. Set the nine `@tiptap/*` entries (`package.json:80-88`) from exact `3.32.2` to exact `3.33.0`.
  2. Set `@mermaid-js/mermaid-cli` to `12.2.0` (`package.json:99`), `@testing-library/user-event` to `^14.6.9` (`:103`), `@vitest/coverage-v8` to `^5.1.0` (`:108`), `@wdio/cli`/`@wdio/local-runner`/`@wdio/mocha-framework`/`@wdio/spec-reporter` to `^10.2.0` (`:110-113`), `eslint-plugin-solid` to `^0.19.0` (`:116`), `jsdom` to `^31.0.0` (`:118`), `typescript-eslint` to `^8.72.2` (`:121`), `@playwright/test` to `^1.65.0` (`:127`), and `undici` to `^8.12.4` (`:128`).
  3. Leave `@vitest/ui`, `vitest`, `webdriverio`, `@wdio/types`, `overrides`, scripts, key order, and formatting untouched.
- Validation:
  - `git diff --numstat -- package.json` prints `21	21	package.json`.
  - `Select-String -Path package.json -Pattern '"@tiptap/[a-z-]+": "3\.33\.0"'` returns nine matches.
  - `Select-String -Path package.json -Pattern '"@vitest/ui": "\^5\.0\.2"','"vitest": "\^5\.0\.0"','"webdriverio": "\^10\.0\.0"','"@wdio/types": "\^10\.0\.0"'` still returns one match per pattern.
  - `Select-String -Path package.json -Pattern '3\.32\.2','jsdom": "\^30'` returns nothing (no-match exits 1, which is the PASS condition).
- Notes: Only version strings change. `@vitest/ui`, `vitest`, `webdriverio`, and `@wdio/types` keep their ranges because they already allow the new release; Task 2 forces their resolution.

### Task 2: Regenerate both lockfiles and unify the lockstep families

- Status: COMPLETED
- Depends On: 1
- Objective: `bun.lock` and `package-lock.json` resolve every bumped package, every `@tiptap/*` package sits at 3.33.0, `vitest`/`@vitest/*` sit at 5.1.0, and all `@wdio/*` plus `webdriverio` sit at 10.2.0.
- Steps:
  1. Run `cmd.exe /c bun install`.
  2. Run `cmd.exe /c "bun update vitest @vitest/ui @vitest/coverage-v8"`, then `cmd.exe /c "bun update @wdio/cli @wdio/local-runner @wdio/mocha-framework @wdio/spec-reporter @wdio/types webdriverio"`.
  3. Restore any `package.json` range that a `bun update` rewrote (compare with `git diff package.json`; the Task 1 strings must survive unchanged).
  4. Run `cmd.exe /c bun install` again, then `cmd.exe /c "npm install --package-lock-only --legacy-peer-deps"`.
  5. Do not edit either lockfile by hand.
- Validation: every command exits 0; no output line contains `incorrect peer dependency`; `git diff --stat` lists only `package.json`, `bun.lock`, and `package-lock.json`.
- Notes: `--package-lock-only` keeps `node_modules/` untouched in the common case; `--legacy-peer-deps` is mandatory because `eslint-plugin-solid` peers on `eslint@^9` while the project uses `eslint@10`.

### Task 3: Verify lockfile contents and Flatpak integrity

- Status: COMPLETED
- Depends On: 2
- Objective: Both lockfiles resolve every bumped package as expected, the families are unified, `package-lock.json` keeps complete integrity metadata, and no Puppeteer entry appears.
- Steps:
  1. Print the resolved versions:
     ```bash
     node -e "const l=require('./package-lock.json'); ['@tiptap/core','@tiptap/extension-text-style','@mermaid-js/mermaid-cli','@testing-library/user-event','@vitest/coverage-v8','@vitest/ui','vitest','@wdio/cli','@wdio/types','webdriverio','eslint-plugin-solid','jsdom','typescript-eslint','@playwright/test','undici'].forEach(p=>console.log(p, l.packages['node_modules/'+p] && l.packages['node_modules/'+p].version))"
     ```
  2. Assert every `@tiptap/*` entry reports 3.33.0, the three `@vitest`/`vitest` entries report 5.1.0, and the six wdio entries report 10.2.0; the other packages match the registry-targets table or a newer in-range version recorded in the Decision Log.
  3. Grep `bun.lock` for the same resolutions, for example `Select-String -Path bun.lock -Pattern '"@tiptap/core@3.33.0"','"vitest@5.1.0"','"@wdio/cli@10.2.0"' -SimpleMatch`.
  4. Confirm the root `"version"` in `package-lock.json` is `0.8.1`, matching `package.json`.
  5. Run the completeness and Puppeteer checks:
     ```bash
     node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(nm.length+' entries, '+c.length+' with resolved+integrity');console.log('puppeteer present:', !!l.packages['node_modules/puppeteer'])"
     ```
- Validation: step 2 assertions hold; step 3 finds the expected `bun.lock` entries; the two counts in step 5 are equal and `puppeteer present: false`. If an entry lacks `resolved`/`integrity`, delete `node_modules/`, run `cmd.exe /c "npm install --legacy-peer-deps"`, then `cmd.exe /c bun install`, and repeat.
- Notes: The completeness check protects the Flatpak `npm ci --offline` build.

### Task 4: Sync the Playwright CI pins

- Status: COMPLETED
- Depends On: none
- Objective: `.github/workflows/ci.yml` pins Playwright to `1.65.0` in both places that track `@playwright/test`.
- Steps:
  1. `.github/workflows/ci.yml:165`: change `key: playwright-chromium-1.64.1-${{ hashFiles('bun.lock') }}` to `key: playwright-chromium-1.65.0-${{ hashFiles('bun.lock') }}`.
  2. `.github/workflows/ci.yml:172`: change `run: bunx playwright@1.64.1 install --with-deps chromium` to `run: bunx playwright@1.65.0 install --with-deps chromium`.
  3. Keep both "bump alongside `@playwright/test`" comments intact.
- Validation:
  - `Select-String -Path .github/workflows/ci.yml -Pattern '1\.65\.0'` returns two matches.
  - `Select-String -Path .github/workflows/ci.yml -Pattern '1\.64\.1'` returns nothing (no-match exits 1, which is the PASS condition).
- Notes: Required by Hard constraint 4 and the npm procedure's `@playwright/test` gotcha.

### Task 5: Apply the GitHub Actions pin bumps

- Status: COMPLETED
- Depends On: none
- Objective: All seven action pins match the PR diffs and every touched workflow lints cleanly.
- Steps:
  1. Replace `Swatinem/rust-cache@c8037a86dde8214a8310e9f54a8fc61ab362aa31 # v2` with `Swatinem/rust-cache@eedcf2fb1c22f010a0eb66b92f378c110977f266 # v2` at all five sites: `.github/workflows/benchmark.yml:29`, `.github/workflows/ci.yml:40,142,359,435`.
  2. Replace `softprops/action-gh-release@efb35369e0ad2afab669f228072c1b0d510eae64 # v3` with `softprops/action-gh-release@8a0cd651e5b2365bd640854a3fa5dfc70e4875f3 # v3` at `.github/workflows/release.yml:73,310`.
  3. Keep every `with:` block, comment, indentation, and surrounding line unchanged.
  4. Run `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/release.yml"`.
- Validation:
  - `Select-String -Path .github/workflows/*.yml -Pattern 'eedcf2fb1c22f010a0eb66b92f378c110977f266'` returns five matches; `c8037a86dde8214a8310e9f54a8fc61ab362aa31` returns nothing.
  - `Select-String -Path .github/workflows/release.yml -Pattern '8a0cd651e5b2365bd640854a3fa5dfc70e4875f3'` returns two matches; `efb35369e0ad2afab669f228072c1b0d510eae64` returns nothing.
  - `git diff --numstat -- .github/workflows` prints `5	5` for `ci.yml`, `1	1` for `benchmark.yml`, and `2	2` for `release.yml`.
  - `actionlint` exits 0.
- Notes: Both are patch/minor moves inside v2/v3 with no input or runner changes (rust-cache 2.9.3 fixes timestamp pruning; action-gh-release 3.0.4 is a maintenance release).

### Task 6: Run the JS validation suite

- Status: COMPLETED
- Depends On: 2, 4
- Objective: The frontend type-checks, lints, and passes its unit and print-layout tests with the new dependency set.
- Steps:
  1. Run `cmd.exe /c bun run type-check`.
  2. Run `cmd.exe /c bun run lint`.
  3. Run `cmd.exe /c bun run test:run`.
  4. Run `cmd.exe /c bun run test:print`.
  5. Run `cmd.exe /c bun run build`.
- Validation: all five commands exit 0. Record the lint warning count and the Vitest file/test counts.
- Notes: A `TS2322: Two different types with this name exist` failure means the `@tiptap` family split; re-check Task 3 rather than loosening types. A `solid/validate-jsx-nesting` error is a real HTML-nesting bug; fix the JSX and record a Decision Log entry. A jsdom 31 failure is scoped to the affected test and must be understood before any test edit.

### Task 7: Upgrade the local Node to v24.22.1

- Status: COMPLETED
- Depends On: none
- Objective: `node --version` prints `v24.22.1`, satisfying `@wdio/cli` 10.2.0's `>=24.22.1 <25` engine range.
- Steps:
  1. Run `nvm install 24.22.1` and `nvm use 24.22.1` (NVM for Windows; the active version is linked at `C:\nvm4w\nodejs`).
  2. Open a fresh shell or re-resolve `node` so the session picks up the new symlink.
  3. Run `cmd.exe /c bun install` once so any Node-dependent postinstall is refreshed.
- Validation:
  - `node --version` prints `v24.22.1`.
  - `npm view @wdio/cli@10.2.0 engines` value is satisfied by the printed version.
  - `cmd.exe /c bun install` exits 0 with no `incorrect peer dependency` line.
- Notes: Node 24.22.1 is the first patch that meets the wdio requirement. Do not change CI's `node-version: 20` pins; those jobs do not run wdio.

### Task 8: Run the Rust suite and the local E2E lane

- Status: COMPLETED
- Depends On: 2, 7
- Objective: The backend still passes and the full WebdriverIO suite passes against the new frontend dependency tree on Node v24.22.1.
- Steps:
  1. Run `cargo test --workspace`.
  2. Run `cmd.exe /c bun run test:e2e:local` (builds the release binary, then runs the clean-mode suite; expect several minutes).
  3. If the E2E run fails, decide whether the cause is dependency-related before changing any test, and record the finding in the Decision Log.
- Validation: `cargo test --workspace` exits 0; the E2E script prints `✔ E2E tests passed` with 0 failing tests.
- Notes: The repo rule runs the local lane for dependency-update scope (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`, E2E rule).

### Task 9: Add the CHANGELOG entry and create scoped commits

- Status: COMPLETED
- Depends On: 3, 5, 6, 8
- Objective: The batch is recorded in `CHANGELOG.md` and the work is split into scoped commits.
- Steps:
  1. Add the entry in the current unreleased/next-version block of `CHANGELOG.md`, with one `### Internal` bullet naming Dependabot `#376`, `#377`, `#379`, `#380` and summarizing the npm, Playwright CI, and actions bumps. Follow `docs/best-practices/WRITING_STYLE.md`.
  2. Confirm `git config user.name` / `user.email`; export `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` for the commits.
  3. Commit 1, npm: `git commit -m "Dependency Update: bump @tiptap, vitest, wdio, jsdom, and other npm dependencies (#379, #380)" -m "<resolved versions summary>. Regenerates both lockfiles. nix/package.nix npmDepsHash refresh omitted (Linux+Nix only)." -- package.json bun.lock package-lock.json`.
  4. Commit 2, CI pins: `git commit -m "Dependency Update: bump GitHub Actions pins and sync Playwright CI pins (#376, #377)" -- .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/release.yml`.
  5. Commit 3, changelog: `git commit -m "docs(changelog): record dependency updates #376-#380" -- CHANGELOG.md`.
  6. Do not stage the plan file or any scratch file.
- Validation: `git log --oneline -3` shows the three commits; `git show --stat --format=%s HEAD~3..HEAD` shows exactly 3 files, 3 files, and 1 file; `git status --porcelain` prints nothing.
- Notes: The pre-commit hook formats staged `src/**` and `src-tauri/**` files only; no such file is staged unless Task 6 forced a JSX fix.

### Task 10: Push, resolve the follow-up PRs, and verify closure

- Status: COMPLETED
- Depends On: 9
- Objective: `master` carries the batch, the Nix CI hash is applied, and no dependency PR remains open.
- Steps:
  1. Push the three commits: `git push origin master`. (Done.)
  2. Watch the Nix workflow for the pushed commit: `gh run list --workflow nix.yml --limit 5`. (Done: run 44900111414 failed with `npmDepsHash is stale. Set it to sha256-ZR9zSKPTMmNlewpAVvOlIFi6rm2hnmp7BDzEiOMEtWc=`.)
  3. Set `nix/package.nix:63` to that value and commit it as `chore(nix): refresh npmDepsHash`, then push again. (Done: `8236d63`; Nix run 44900227037 passed.)
  4. Confirm Dependabot closed #376, #377, #379, and #380. (Done: all four are CLOSED.)
  5. Dependabot recreated the npm groups as #383 (7 dev updates) and #384 (13 prod updates) against the new `master`. Apply them: fetch `pull/383/head` and `pull/384/head`, edit `package.json` to the union of their diffs, regenerate both lockfiles, and repeat the Task 1-3 checks (including lockstep families and the Playwright pins if `@playwright/test` changes).
  6. Run type-check, lint, `test:run`, `test:print`, `build`, and `test:e2e`; then commit the second batch as `Dependency Update: ... (#383, #384)` plus a CHANGELOG update, and push.
  7. Read the new Nix hash from the failed Nix run and commit `chore(nix): refresh npmDepsHash` again, then push.
  8. Confirm `gh pr list --state open` shows no Dependabot PR. If Dependabot opens another group for versions newer than the registry targets applied here, stop and report it instead of entering a third batch.
  9. Remove any PR diff captures or probe folders created under `$env:TEMP` or `D:\Repos\scratch`.
  10. Inspect `git status --short`; confirm it prints nothing (the plan file stays invisible because `docs/plans/` is locally excluded).
  11. Run every item in `## Pre-flight Checks`, then confirm each decisive signal in `## Final Verification`.
- Validation:
  - `git log --oneline -8 origin/master` shows the dependency commits for #376-#380 and #383-#384 plus the two `chore(nix)` commits.
  - `gh run list --workflow nix.yml --limit 1` reports a successful conclusion for the final push.
  - `gh pr list --state open` lists no Dependabot PR.
  - `git diff --stat` is empty and `git status --porcelain` prints nothing.
- Notes: If a Nix job fails without a `stale` hash message, that is a genuine build error; investigate it instead of editing the hash. Do not hand-close the Dependabot PRs.

## Project Gates

- **Post-task checklist, dependency-update scope**: full test suite + type-check + lint are mandatory (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`).
- **E2E rule**: a dependency-update scope runs `cmd.exe /c bun run test:e2e:local` locally; Task 7 satisfies it.
- **Command wrappers**: project commands run via `cmd.exe /c ...`; `cargo` runs bare from the repo root with `--workspace`.
- **Commit contract**: `Dependency Update: <short-summary>` for dependency commits; user identity (no LLM author, no co-author).
- **Commit scoping**: one ecosystem per commit; always commit with explicit pathspecs (Hard constraint 5).
- **Dual lockfiles**: `bun.lock` and `package-lock.json` are committed in the same change set.
- **`@tiptap` lockstep**: all nine packages must resolve to 3.33.0.
- **`vitest`/`@vitest` and `@wdio`/`webdriverio` lockstep**: each family resolves to one version.
- **Playwright pins**: `.github/workflows/ci.yml:165,172` must move to `1.65.0`.
- **npmDepsHash**: applied as the `chore(nix)` follow-up in Task 10, from the Nix CI annotation (Windows host).
- **Push**: `git push origin master` is in scope for this task (user-approved); never force-push.
- **PR closure**: Dependabot closes #376, #377, #379, and #380 itself; never close them by hand.
- **Local Node**: v24.22.1 is required for `@wdio/cli` 10.2.0 (Task 7).
- **Formatting hooks**: `.githooks/pre-commit` formats staged `src/**` and `src-tauri/**` files only; do not bypass it.
- **Coverage/CRAP gates**: unaffected unless a JSX fix changes source lines.
- **Docs**: no user-facing behavior changes, so no `website/docs-src/` update is required.

## Pre-flight Checks

Run before the plan may reach `COMPLETED`. This is a named checklist of this project's actual
commands, distinct from per-task validation: per-task validation proves one task worked, these
prove the repository as a whole is in a shippable state.

- [x] `cmd.exe /c bun run type-check` (exit 0)
- [x] `cmd.exe /c bun run lint` (exit 0; 0 errors, 14 warnings: 7 pre-existing complexity + 7 stale disable directives, see DEC-002)
- [x] `cmd.exe /c bun run test:run` (118 files, 1325 tests passed)
- [x] `cmd.exe /c bun run test:print` (1 passed)
- [x] `cmd.exe /c bun run build` (exit 0, built in 7.78 s)
- [x] `cargo test --workspace` (exit 0: 321 core + 595 app + 42 crypto)
- [x] `cmd.exe /c "actionlint .github/workflows/ci.yml .github/workflows/benchmark.yml .github/workflows/release.yml"` (exit 0)
- [x] `cmd.exe /c bun run test:e2e:local` on Node v24.22.1 (6/6 spec files, plus CI E2E Tests job success on `d9ea378`)
- [x] `gh pr list --state open` lists no Dependabot PR (all six closed)
- [x] `git status --porcelain` prints nothing

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what the plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

### DEC-001 — `bun update` range rewrites were restored; npm needed an explicit `vitest` update

- Date: 2026-11-21
- Task: 2
- Decision: `bun update` rewrote the ranges of `@vitest/coverage-v8`, `@vitest/ui`, `vitest`, `@wdio/types`, and `webdriverio` to caret pins on the newest patch. The five ranges were restored to their Task 1 strings (`^5.1.0`, `^5.0.2`, `^5.0.0`, `^10.0.0`, `^10.0.0`), and the resolved versions came from the rewritten lockfiles. `npm install --package-lock-only` then left `vitest` and `@vitest/ui` at 5.0.5 because the old lockfile entries still satisfied the restored ranges, so `npm update vitest @vitest/ui --package-lock-only --legacy-peer-deps` was run to move both to 5.1.1.
- Rationale: the runbook gotcha says to restore any range `bun update` rewrites, and the Dependabot PRs do not change these five ranges. Without the explicit npm update, the two lockfiles disagreed on the `vitest` family, which Hard constraint 3 forbids. Now `vitest`, `@vitest/ui`, and `@vitest/coverage-v8` are all 5.1.1 in both lockfiles, and all six wdio packages are 10.2.0.

### DEC-002 — Seven stale `no-unassigned-vars` disable directives are left in place as warnings

- Date: 2026-11-21
- Task: 6
- Decision: `bun run lint` exits 0 with 14 warnings: the 7 pre-existing complexity warnings plus 7 new "Unused eslint-disable directive (no problems were reported from `no-unassigned-vars`)" warnings in `DiaryEditor.tsx:130`, `EditorToolbar.tsx:183,185,187`, `TitleEditor.tsx:17`, `Sidebar.tsx:21`, and `SearchBar.tsx:24`. The directives were not removed in this batch.
- Rationale: eslint-plugin-solid 0.19.0 turns the core `no-unassigned-vars` rule off in favour of `solid/no-unassigned-vars`, so the old disable comments no longer disable anything. The plan's non-goal keeps application source out of a dependency batch unless a gate fails, and lint exits 0. Removing the seven comments is a separate cleanup so this commit stays a pure dependency update.

### DEC-003 — msedgedriver 157.0.4341.60 was extracted by hand because `Expand-Archive -Force` failed

- Date: 2026-11-21
- Task: 8
- Decision: the first E2E run failed before any test started: `wdio.conf.ts:98` uses `Expand-Archive -Force`, and the local PowerShell 7.7 module raised `Cannot find an overload for "ExtractToDirectory" and the argument count: "3"`, so `ensureCachedDriver` threw and `tauri-driver` never started. The zip was downloaded from the same Microsoft CDN URL and extracted with `tar -xf` into `.drivers/msedgedriver-157.0.4341.60.exe`, then `bun run test:e2e` passed 6/6 spec files.
- Rationale: the failure is in the local PowerShell archive module, not in the dependency bump and not in the app. The cached driver is an ignored local artifact, so no repository file changes. The helper is left unchanged to keep this commit scoped.

### DEC-004 — Dependabot recreated the npm groups as #383 and #384, and Playwright resolved to 1.65.1

- Date: 2026-11-21
- Task: 10
- Decision: after the batch-1 push, Dependabot closed #376/#377/#379/#380 and opened two new groups against the new `master`: #383 (7 dev updates) and #384 (13 prod updates, including `@tiptap/*` 3.34.0). Both were applied in the same work session. `bun install` then resolved `@playwright/test` 1.65.1 (from the `^1.65.0` range), so `.github/workflows/ci.yml:165,172` were moved from the `1.65.0` pins to `1.65.1`.
- Rationale: the user's request was to clear all open dependency PRs, so the newly opened groups are the same task, not a new one. The CI pin comment requires the exact version resolved in `bun.lock`; 1.65.0 would install a browser revision that may not match the 1.65.1 test runner. Batch 2 passed type-check, lint, 1325 unit tests, the print test, the build, and E2E 6/6.

## Final Verification

The end-to-end check is Task 10 with the full `## Pre-flight Checks` list. The decisive signals are:
both lockfiles list all nine `@tiptap/*` packages at one version and the `vitest` and `@wdio`
families unified; `package-lock.json` keeps `resolved` + `integrity` on every entry and has no
Puppeteer entry; `ci.yml` pins Playwright `1.65.0`; the workflows pin
`Swatinem/rust-cache@eedcf2fb` and `softprops/action-gh-release@8a0cd65`; the unit, print-layout,
build, Rust, and E2E suites pass on Node v24.22.1; `origin/master` carries the four dependency
commits plus the two `chore(nix)` hash commits (`d9ea378`); Nix run 44902285571 and CI run
44902285627 both pass, including the Flatpak and E2E jobs; Dependabot has closed all six PRs; and
the worktree is clean apart from the locally excluded plan file.

## Approval Gate

Approved by the user on 2026-11-21.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" "docs/plans/2026-11-21-apply-dependabot-dependency-prs-376-380-plan.md" --dir docs/plans --strict
0 error(s), 0 warning(s)
```

Run: 2026-11-21 (final run after Task 10 closed)

## Execution Notes

- Update task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
