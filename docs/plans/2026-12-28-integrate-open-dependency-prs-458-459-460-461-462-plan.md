# Integrate open dependency PRs 458 459 460 461 462

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.0.0
- Template: simple
- Tracking: tracked (by user request)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Context For A Clean Session

- Repository: `D:/Repos/mini-diarium`, branch `master`, clean at `8f7e3f5e7732d0e01565935a389dbdc519e185b3` (`git status --short --branch`; `git rev-parse HEAD` equals `git rev-parse origin/master`). Shell is PowerShell on Windows 11. Run project commands as written from the repo root (root `CLAUDE.md` "Windows shells").
- Stack and versions that matter: Cargo workspace with members `src-tauri`, `crates/mini-diarium-core`, `crates/mini-diarium-crypto`; Cargo/rustc `1.95.0`; Tauri `2.13.1`, `windows` `0.62.2`, `webview2-com` `0.39.1`; Bun `1.3.14`, Node `v26.14.0`, npm `11.21.3`; project version `0.11.0` (`package.json:3`, `package-lock.json:3`); `actionlint` `1.7.12` is installed. WSL Ubuntu exists and is stopped; it has no `cargo` or `rustc`.
- Exact commands:
  - Lockfiles: `bun install`; `npm install --package-lock-only --legacy-peer-deps`
  - Frontend checks: `bun run type-check`; `bun run lint`; `bun run format:check`; `bun run test:run`
  - E2E: `bun run test:e2e:local`
  - Backend checks: `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all --check`; `cargo build -p mini-diarium --features custom-protocol`; `cargo metadata --locked --format-version 1 | Out-Null`
  - Cargo updates (verified syntax): `cargo update -p zbus --precise 5.19.0`; `cargo update -p rustix --precise 1.1.6`; `cargo update -p rusqlite --precise 0.44.0`
  - Workflow lint: `actionlint .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/release.yml`
  - Nix hash (inside WSL Ubuntu, per `docs/NIX_WINDOWS_WSL.md`): `task_nix_dir=$(mktemp -d /tmp/fenmark-nix-XXXXXXXX)`, download `nix-portable` v012 x86_64, `export NP_LOCATION="$task_nix_dir/state"`, `export NP_RUNTIME=proot`, then `"$task_nix_dir/nix-portable" nix run --extra-experimental-features 'nix-command flakes' --option sandbox false nixpkgs#prefetch-npm-deps -- package-lock.json`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Open dependency PRs | #462 npm prod group, #461 GitHub Actions group, #460 cargo `zbus` 5.18.0→5.19.0, #459 cargo `rusqlite` 0.43.0→0.44.0, #458 cargo `rustix` 1.1.4→1.1.6 | `gh pr list --state open --limit 100 --json number,title,headRefName,labels,files` |
| #462 npm scope | Branch `dependabot/npm_and_yarn/prod-dependencies-39c2bfa919`; labels `dependencies`/`javascript`; files `package.json`, `package-lock.json`; 12 `package.json` lines: `@solidjs/web` `^2.0.4`→`^2.0.6`, nine `@tiptap/*` exact `3.35.2`→`3.35.3` (`package.json:91-103`), `browserslist` `^4.29.6`→`^4.30.0` (`package.json:104`), `dompurify` `^3.5.0`→`^3.5.2` (`package.json:105`); PR body also resolves `solid-js` 2.0.5→2.0.6 while its range stays `^2.0.4` (`package.json:109`) | `gh pr view 462 --json title,body,labels,files,headRefName`; `gh api "repos/fjrevoredo/mini-diarium/contents/package.json?ref=dependabot/npm_and_yarn/prod-dependencies-39c2bfa919" -H "Accept: application/vnd.github.raw"`; `git diff --no-index -- package.json $env:TEMP\pr462-package.json` |
| #462 peer family | `@solidjs/web@2.0.6` has `peerDependencies.solid-js: "^2.0.6"`; both lockfiles must resolve `@solidjs/web` 2.0.6 and `solid-js` 2.0.6 while `package.json` keeps `solid-js` range `^2.0.4` | `npm view @solidjs/web@2.0.6 peerDependencies dependencies version --json`; `npm view solid-js@2.0.6 version --json`; `Select-String -Path package.json -Pattern '"solid-js"'` |
| #462 lockfile state | Current `package-lock.json` root/package/`packages[""]` version all `0.11.0`, 977 `node_modules/*` entries, 977 with both `resolved` and `integrity`. PR lockfile has unrelated churn (for example it removes the `@napi-rs/canvas` entries); PR `Nix build` fails with stale hash `sha256-hbpjM09/4+AwMmhOOoU8NJk2nIflqyaz2Vqi2Id06vs=` computed on that PR lockfile | `node -e "const l=require('./package-lock.json');const nm=Object.keys(l.packages).filter(k=>k.startsWith('node_modules/'));const c=nm.filter(k=>l.packages[k].resolved&&l.packages[k].integrity);console.log(l.version,l.packages[''].version,nm.length,c.length)"`; `gh pr checks 462`; `gh run view 52188111053 --job 161381175135 --log-failed`; `git diff` of PR head `package-lock.json` |
| Current npmDepsHash | `npmDepsHash = "sha256-t5+2PIwSJpOYzHLgrqwDiOdAXmNE3jxkdpZapXrXLYU="` at `nix/package.nix:70` | `Select-String -Path nix/package.nix -Pattern 'npmDepsHash'` |
| #461 actions scope | Branch `dependabot/github_actions/github-actions-675f15a8eb`; files `.github/workflows/ci.yml`, `codeql.yml`, `release.yml`; 7 updates: `Swatinem/rust-cache` `df37377b`→`770a4141` (`# v2`), `awalsh128/cache-apt-pkgs-action` `2.0.4`→`2.1.0`, `tauri-apps/tauri-action` `1.0.0`→`1.0.1`, `github/codeql-action/init` and `/analyze` `4.39.6`→`4.39.7`, `softprops/action-gh-release` `3.0.6`→`3.1.0`, `signpath/github-action-submit-signing-request` `3.2`→`3.3`; all patch/minor, no major | `gh pr view 461 --json title,body,labels,files,headRefName`; `gh pr diff 461`; `actionlint -version` |
| #461 usage review | `release.yml:78` creates a draft release; matrix jobs upload distinct platform artifacts from `release-artifacts/*` (`release.yml:351-357`); `publish-release` verifies expected asset names before publishing. Softprops v3.1.0 notes require unique asset names, verified uploads, and one publisher per release; the workflow already uploads per-platform distinct asset names. Tauri-action 1.0.1 retries `latest.json` uploads and fixes an `.msi` language issue. Cache-apt 2.1.0 adds restore hooks; CodeQL 4.39.7 is a security update; rust-cache update is v2.9.x. Signpath v3.3 has no GitHub release-note body beyond its tag and v2 notes link to the vendor changelog. No breaking inputs were found for current usage | release notes in `gh pr view 461 --json body`; `gh api repos/signpath/github-action-submit-signing-request/releases --jq '.[0:4][] | [.tag_name,.name]'`; `Select-String -Path .github/workflows/release.yml -Pattern 'softprops/action-gh-release' -Context 0,25`; `Select-String -Path .github/workflows/release.yml -Pattern 'Upload release artifacts' -Context 0,10` |
| #460 zbus scope | Branch `dependabot/cargo/zbus-5.19.0`; files `Cargo.lock` only; bumps `zbus`/`zbus_macros` 5.18.0→5.19.0 plus `zvariant`/`zvariant_derive` 5.13.1→5.15.1, `zvariant_utils` 3.5.0→4.2.0, new `zcheapstr` 1.4.0. PR `Lint (Rust)` fails because Linux clippy with `-D warnings` sees deprecated `Builder::unix_stream` at `src-tauri/src/portal.rs:173` and `:186`. zbus 5.19.0 blocking `Builder::async_io_unix_stream` exists under default `async-io` feature and accepts `std::os::unix::net::UnixStream` on Unix | `gh pr view 460 --json files,labels,headRefName`; `gh pr diff 460`; job `161380493017` failed log; `src-tauri/src/portal.rs:107-190`; inspected zbus 5.19.0 crate source `src/blocking/connection/builder.rs:96-99` and `src/connection/builder.rs:207-232` |
| #459 rusqlite scope | Branch `dependabot/cargo/rusqlite-0.44.0`; files `Cargo.lock`, `crates/mini-diarium-core/Cargo.toml`; manifest line `crates/mini-diarium-core/Cargo.toml:37` `rusqlite = { version = "0.43", features = ["bundled"] }`→`0.44`; lockfile moves `rusqlite` 0.43.0→0.44.0, `libsqlite3-sys` 0.40.0→0.41.0, `sqlite-wasm-rs` 0.6.3→0.7.1. PR `Test (backend)`, `Lint (Rust)`, and `Build (Linux)` pass | `gh pr view 459 --json files,labels,headRefName,title`; `gh pr diff 459`; `gh pr checks 459`; `Select-String -Path crates/mini-diarium-core/Cargo.toml -Pattern 'rusqlite'` |
| #458 rustix scope | Branch `dependabot/cargo/minor-and-patch-7f04172bb5`; files `Cargo.lock` only; bumps `rustix` 1.1.4→1.1.6. PR backend, Rust lint, and frontend checks pass | `gh pr view 458 --json files,labels,headRefName,title`; `gh pr diff 458`; `gh pr checks 458` |
| Cargo PR side hunk | All three cargo PR diffs also move `dirs-sys` 0.5.0's `windows-sys` edge from 0.61.2 to 0.101.0 (`dirs-sys` requires `windows-sys >= 0.59.0`; `Cargo.lock` already has `windows-sys` 0.101.0 from #423). Current lock has `windows-sys` 0.45.0, 0.59.0, 0.61.2, 0.101.0, `windows` 0.62.2, `webview2-com` 0.39.1, `syn` 2.0.119 and 3.0.10 | `gh pr diff 460`; `gh pr diff 459`; `gh pr diff 458`; `Select-String -Path Cargo.lock -Pattern '^name = "(windows-sys|windows|webview2-com|syn)"$' -Context 0,2`; `Get-Content` of registry `dirs-sys-0.5.0/Cargo.toml` |
| Cargo update syntax and combined result | Cargo `1.95.0` rejects `-p <crate>@<target>` (`cargo update -p rustix@1.1.6 --dry-run` exits 101 "did not match any packages"); `cargo update -p <crate> --precise <target> --dry-run` works. A scratch worktree at `8f7e3f5e` with all three targeted updates changed `Cargo.lock` by 56 lines and `crates/mini-diarium-core/Cargo.toml`; the combined diff contains the shared `dirs-sys` edge `"windows-sys 0.61.2"`→`"windows-sys 0.101.0"` and leaves `windows` 0.62.2 and `webview2-com` 0.39.1 unchanged | `cargo update -p rustix@1.1.6 --dry-run`; `cargo update -p zbus --precise 5.19.0 --dry-run`; scratch worktree at `D:/Repos/scratch/dep-pr-selfcheck-cargo` run then removed |
| Commit identity / convention | `git config user.name` = `Francisco J. Revoredo`; `git config user.email` = `fjrevoredo@gmail.com`; prior dependency commits use `Dependency Update: ...` messages with no co-author and no push; prior batch used one commit per ecosystem, one changelog commit, and one plan commit | `git config user.name`; `git config user.email`; `git log --oneline --grep='Dependency Update' -8` |
| Changelog shape | `CHANGELOG.md` has `## [Unreleased]` at line 37 and `### Internal` at line 57, ending before `## [0.11.0]` at line 65; prior dependency updates add one bullet under `### Internal` | `Select-String -Path CHANGELOG.md -Pattern '^## \[Unreleased\]|^### Internal|^## \[0\.11\.0\]'` |
| Plan convention | `docs/plans/` holds tracked plans; completed dependency plans are committed there and later archived under `docs/archive/` | `git ls-files docs/plans`; `Get-ChildItem docs/archive -Filter '*dependency*'` |

### Hard constraints

1. Never hand-edit `bun.lock`, `package-lock.json`, or `Cargo.lock`; regenerate them with package managers. Manual edits break frozen-lockfile installs, integrity checks, and Flatpak/Nix builds.
2. Keep `bun.lock`, `package-lock.json`, and `nix/package.nix` `npmDepsHash` synchronized with `package.json`. A stale `bun.lock` fails CI at `bun install --frozen-lockfile`, a stale `npmDepsHash` fails the Nix workflow, and missing `resolved`/`integrity` entries fail Flatpak `npm ci --offline`.
3. Keep lockstep families aligned: all nine `@tiptap/*` packages at `3.35.3`, and `@solidjs/web` 2.0.6 with `solid-js` 2.0.6 in both lockfiles. A split family causes duplicate types or peer-invalid lockfiles.
4. Do not change `windows` 0.62.2 or `webview2-com` 0.39.1 versions, or any unrelated crate version. If a fresh `cargo update` reports a non-additive change to any `windows-*` or `webview2-com` crate, stop and record a Decision Log entry (Tauri's transitive crates own those types). The expected `dirs-sys` → `windows-sys` 0.101.0 edge change reuses an existing crate version and is not a version change; record it in the Decision Log during Task 3.
5. Limit tracked edits to `package.json`, `bun.lock`, `package-lock.json`, `nix/package.nix`, `.github/workflows/ci.yml`, `.github/workflows/codeql.yml`, `.github/workflows/release.yml`, `Cargo.lock`, `crates/mini-diarium-core/Cargo.toml` (rusqlite line only), `src-tauri/src/portal.rs` (two builder calls only), `CHANGELOG.md`, and this plan. Editing other application source or unrelated manifest ranges expands scope beyond the runbook.
6. Commit with the user's git identity only (`Francisco J. Revoredo <fjrevoredo@gmail.com>`), no LLM author and no co-author trailer, no push; do not close or comment on PRs without explicit user approval.
7. `bun run test:e2e:local` is mandatory because this is a dependency-update scope (`docs/best-practices/POST_TASK_BEST_PRACTICES.md` E2E rule).
8. The `npmDepsHash` refresh is the only permitted deferral: if WSL `nix-portable` cannot compute it, record a Decision Log entry with the exact Phase 5 follow-up (after push: read `npmDepsHash is stale. Set it to sha256-...` from the failed Nix run, set `nix/package.nix`, commit `chore(nix): refresh npmDepsHash`, push, require Nix workflow to pass).
9. Do not copy the PR #462 stale Nix hash `sha256-hbpjM09/4+AwMmhOOoU8NJk2nIflqyaz2Vqi2Id06vs=`; it belongs to the PR's different `package-lock.json`.
10. Keep `src-tauri/src/portal.rs` limited to the zbus deprecation migration. This file is Linux-only (`#[cfg(target_os = "linux")]` module), so the Windows host cannot compile it; verify the new call signatures against zbus 5.19.0 source and note Linux CI verification as pending after push.

## Goal

Integrate all five open dependency PRs (#462 npm, #461 GitHub Actions, #460 `zbus`, #459 `rusqlite`, #458 `rustix`) into local `master`: both npm lockfiles and `package-lock.json` stay healthy with a refreshed `npmDepsHash`, all workflow pins match #461, `Cargo.lock` takes the targeted crate updates plus the reproduced `dirs-sys` → `windows-sys` 0.101.0 edge with `windows`/`webview2-com` versions unchanged, `src-tauri/src/portal.rs` uses the non-deprecated zbus builder, all local frontend, backend, action, formatting, lint, and E2E gates pass, `CHANGELOG.md` records the updates, and scoped local commits exist without a push.

## Scope

- `package.json`: apply #462's 12 dependency range bumps; `bun.lock` and `package-lock.json` regenerated (including `solid-js` 2.0.6 under its unchanged `^2.0.4` range); `nix/package.nix` `npmDepsHash` refreshed or Phase 5 deferral recorded.
- `.github/workflows/ci.yml`, `.github/workflows/codeql.yml`, `.github/workflows/release.yml`: apply #461's 7 action pin updates.
- `Cargo.lock`: `zbus`/`zbus_macros` 5.19.0 and companions (#460), `rustix` 1.1.6 (#458), `rusqlite` 0.44.0 with `libsqlite3-sys` 0.41.0 and `sqlite-wasm-rs` 0.7.1 (#459).
- `crates/mini-diarium-core/Cargo.toml:37`: `rusqlite` version `0.43`→`0.44`.
- `src-tauri/src/portal.rs:173` and `:186`: `Builder::unix_stream`→`Builder::async_io_unix_stream` for zbus 5.19.0.
- `CHANGELOG.md`: one `### Internal` bullet under `## [Unreleased]`.
- `docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md`: this plan, committed separately after completion.

## Non-Goals

- Bumping `windows`, `webview2-com`, Tauri, or any crate beyond the targeted updates in #458, #459, and #460.
- Editing application source, website files, docs beyond this plan/CHANGELOG, or unrelated manifest ranges.
- Changing Playwright CI pins (no `@playwright/test` bump in this batch).
- Pushing to `master`, merging or closing PRs, or running hosted CI (the user pushes later).
- Running Linux-only Rust compilation on the Windows host; Linux CI verifies `portal.rs` after push.

## Assumptions

- All five open dependency PRs are in scope for "open dependencies".
- Cargo `1.95.0` requires `cargo update -p <crate> --precise <version>` (the runbook's `<crate>@<to-version>` form fails). A scratch worktree with all three targeted updates reproduces Dependabot's shared `dirs-sys` → `windows-sys` 0.101.0 edge change while keeping `windows` 0.62.2 and `webview2-com` 0.39.1. The edge move reuses the already-present `windows-sys` 0.101.0 and keeps 0.61.2 for other crates; it is accepted under the `windows-*` guard.
- `solid-js` stays at range `^2.0.4` in `package.json` to match PR #462's `package.json`, while both lockfiles resolve `solid-js` 2.0.6 because `@solidjs/web@2.0.6` requires peer `solid-js@^2.0.6`.
- All #461 action bumps are compatible: all are patch/minor, no major version, and release notes show no required workflow input changes for current usage; `actionlint` and hosted CI verify the YAML.
- WSL Ubuntu `nix-portable` per `docs/NIX_WINDOWS_WSL.md` is usable on this machine; if not, Task 1 records the Phase 5 deferral.
- The zbus 5.19.0 `async_io_unix_stream` method accepts the existing `std::os::unix::net::UnixStream` values in `portal.rs` because the crate uses its default `async-io` feature; Windows builds skip `portal.rs`, and Linux clippy in CI verifies it after push.
- The `@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, `solid-js` 2.0.6, `browserslist` 4.30.0, and `dompurify` 3.5.2 updates are compatible; type-check, lint, unit tests, and local Windows E2E are the proof.

## Open Questions

- None.

## Tasks

### Task 1: Apply #462 npm bump, lockfiles, and npmDepsHash

- Status: COMPLETED
- Depends On: none
- Objective: `package.json` matches PR #462's 12 dependency bumps; `bun.lock` and `package-lock.json` resolve all target versions including `solid-js` 2.0.6 and `@solidjs/web` 2.0.6; lockfile integrity is complete; `nix/package.nix` `npmDepsHash` matches the new `package-lock.json` or the Phase 5 deferral is recorded.
- Steps:
  1. Edit `package.json:91-105` to apply exactly PR #462's `package.json` diff: `@solidjs/web` to `^2.0.6`, the nine `@tiptap/*` entries to `3.35.3`, `browserslist` to `^4.30.0`, and `dompurify` to `^3.5.2`; keep `solid-js` at `^2.0.4` and preserve order/formatting.
  2. Run `bun install` (confirmed in a temp copy to leave `solid-js` at 2.0.5), then run `bun update solid-js`, restore the `package.json` `solid-js` range to `^2.0.4` (bun rewrites it to `^2.0.6`), and rerun `bun install`; the temp copy kept `solid-js` 2.0.6 in `bun.lock` after the range restore.
  3. Run `npm install --package-lock-only --legacy-peer-deps` (confirmed in a temp copy to keep `solid-js` 2.0.5), then run `npm update solid-js @solidjs/web --package-lock-only --legacy-peer-deps` (confirmed in a temp copy to resolve `solid-js` 2.0.6 while `package.json` stays `^2.0.4`), and rerun `npm install --package-lock-only --legacy-peer-deps`.
  4. Confirm both lockfiles resolve `@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, `solid-js` 2.0.6, `browserslist` 4.30.0, and `dompurify` 3.5.2; run the node completeness command and if any `node_modules/*` entry lacks `resolved`/`integrity`, delete `node_modules/`, run `npm install --legacy-peer-deps`, then `bun install`, and repeat the completeness check.
  5. In WSL Ubuntu, follow `docs/NIX_WINDOWS_WSL.md` to run `prefetch-npm-deps -- package-lock.json` with `nix-portable` v012; set `npmDepsHash` in `nix/package.nix:70` to the printed `sha256-...` value, then remove only that temporary WSL directory. If the command cannot run or fails without printing a hash, record a Decision Log entry with the Phase 5 follow-up and leave `nix/package.nix` unchanged.
  6. Do not commit in this task; Task 8 commits.
- Validation: `git diff --stat` lists only `package.json`, `bun.lock`, `package-lock.json`, and (unless deferred) `nix/package.nix`; `Select-String`/node checks show all target versions in both lockfiles and package-lock root version `0.11.0`; `bun install --frozen-lockfile` exits 0; node completeness prints equal counts with all entries resolved+integrity; `Select-String -Path nix/package.nix -Pattern 'npmDepsHash'` shows the new hash or the Decision Log holds the deferral.
- Notes: PR #462's raw `package-lock.json` diff is not applied (it removes unrelated entries such as `@napi-rs/canvas`). Regenerate both lockfiles locally; do not copy its stale Nix hash. `solid-js` range stays `^2.0.4`; both lockfiles must resolve 2.0.6. Temp-copy test confirmed npm leaves `solid-js` at 2.0.5 without the explicit `npm update` step; the lockfile commands were corrected for deterministic results. Result: `package.json` matches PR #462 head; both lockfiles resolve all target versions; frozen install passes; `977 977` resolved+integrity entries; `npmDepsHash` refreshed to `sha256-vfOnS577nHIMBJkH3GD5DnH/BDDe64QglVoiIfsM5nI=`.

### Task 2: Apply #461 GitHub Actions pin bumps

- Status: COMPLETED
- Depends On: none
- Objective: The 7 action pin updates from PR #461 are applied across `.github/workflows/ci.yml`, `.github/workflows/codeql.yml`, and `.github/workflows/release.yml`; `actionlint` passes; no other files change.
- Steps:
  1. Apply exactly `gh pr diff 461` to `.github/workflows/ci.yml` (`Swatinem/rust-cache` 4 occurrences `df37377b3192c40600c03a34012e0a8131f55926`→`770a4141d216c808f6a0edd5ce7e70f2a7731e2f`, `awalsh128/cache-apt-pkgs-action` 2 occurrences `9b0ebd26...`→`e2386ded... # v2.1.0`, `tauri-apps/tauri-action` 2 occurrences `1deb371b...`→`2bdb9344... # v1.0.1`), `.github/workflows/codeql.yml` (`github/codeql-action/init` and `/analyze` `81959589...`→`536ab0cf... # v4.39.7`), and `.github/workflows/release.yml` (`softprops/action-gh-release` 2 occurrences `76df9a0d...`→`b8fc24e1... # v3`, `tauri-apps/tauri-action` `1deb371b...`→`2bdb9344... # v1.0.1`, `signpath/github-action-submit-signing-request` 2 occurrences `a2c5b60d...`→`f6fab669... # v3.3`). Preserve comments, indentation, and surrounding steps.
  2. Confirm no major version bump requires a workflow usage change; release notes for softprops v3.1.0, cache-apt v2.1.0, tauri-action v1.0.1, codeql 4.39.7, and rust-cache are reviewed in the fact table. Signpath v3.3 has no GitHub release-note body, so treat it as a minor refresh and rely on `actionlint` plus hosted CI.
  3. Run `actionlint .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/release.yml`.
  4. Do not commit in this task; Task 8 commits.
- Validation: `actionlint .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/release.yml` exits 0; `git diff --stat` lists only those three workflow files; `Select-String` confirms all new pins are present and old pins are absent; `git diff` matches PR #461's action-line changes.
- Notes: No major bumps. Softprops v3.1.0 hardens asset checks; current release workflow already uploads distinct per-platform asset names. Result: 7 pin updates applied across 3 workflows (15 line replacements); old pins absent; `actionlint` exits 0.

### Task 3: Apply #460, #458, #459 Cargo updates and backend checks

- Status: COMPLETED
- Depends On: none
- Objective: `Cargo.lock` resolves `zbus` 5.19.0, `rustix` 1.1.6, and `rusqlite` 0.44.0 (with `libsqlite3-sys` 0.41.0 and `sqlite-wasm-rs` 0.7.1); `crates/mini-diarium-core/Cargo.toml:37` pins `rusqlite = "0.44"`; `src-tauri/src/portal.rs` uses `Builder::async_io_unix_stream`; `windows` 0.62.2 and `webview2-com` 0.39.1 stay unchanged; all Windows backend checks pass.
- Steps:
  1. Run `cargo update -p zbus --precise 5.19.0` and inspect `git diff Cargo.lock` for `zbus`/`zbus_macros` 5.19.0, `zvariant`/`zvariant_derive` 5.15.1, `zvariant_utils` 4.2.0, and `zcheapstr` 1.4.0 (dry-run verified this exact set).
  2. Edit `src-tauri/src/portal.rs:173` and `:186` to replace `Builder::unix_stream(portal_end)` and `Builder::unix_stream(app_end)` with `Builder::async_io_unix_stream(portal_end)` and `Builder::async_io_unix_stream(app_end)`. This fixes the zbus 5.19.0 deprecation that fails Linux clippy `-D warnings` (PR #460 job `161380493017`).
  3. Run `cargo update -p rustix --precise 1.1.6` and inspect `git diff Cargo.lock` for `rustix` 1.1.6 (dry-run verified this is the latest available within the target; crates.io also has 1.1.7, so the `--precise` pin matters).
  4. Edit `crates/mini-diarium-core/Cargo.toml:37` from `rusqlite = { version = "0.43", features = ["bundled"] }` to `rusqlite = { version = "0.44", features = ["bundled"] }`; run `cargo update -p rusqlite --precise 0.44.0` and inspect `git diff Cargo.lock` for `rusqlite` 0.44.0, `libsqlite3-sys` 0.41.0, and `sqlite-wasm-rs` 0.7.1 (scratch worktree verified this exact result).
  5. Inspect combined `git diff Cargo.lock`: expect the target versions above plus the `dirs-sys` dependency edge `"windows-sys 0.61.2"`→`"windows-sys 0.101.0"` (reproduced in the scratch worktree and present in all three PR diffs; `windows-sys` 0.61.2 and 0.101.0 both remain in the lockfile). Confirm no `windows` 0.62.2 or `webview2-com` 0.39.1 version changes; if any `windows-*` or `webview2-com` crate version changes non-additively, stop and record a Decision Log entry before continuing.
  6. Run `cargo metadata --locked --format-version 1 | Out-Null`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, and `cargo build -p mini-diarium --features custom-protocol`; fix update-related failures or mark the task `BLOCKED` with the failure.
  7. Do not commit in this task; Task 8 commits.
- Validation: `git diff --stat` lists only `Cargo.lock`, `crates/mini-diarium-core/Cargo.toml`, and `src-tauri/src/portal.rs`; `Select-String` on `Cargo.lock` shows `zbus` 5.19.0, `rustix` 1.1.6, `rusqlite` 0.44.0, `libsqlite3-sys` 0.41.0, `sqlite-wasm-rs` 0.7.1, `windows` 0.62.2, `webview2-com` 0.39.1; `Select-String -Path src-tauri/src/portal.rs -Pattern 'Builder::unix_stream'` finds nothing and `Builder::async_io_unix_stream` appears at both call sites; all five cargo commands exit 0.
- Notes: `portal.rs` is Linux-only (`src-tauri/src/lib.rs:14-15`) and is not compiled on Windows; the zbus 5.19.0 source confirms `async_io_unix_stream` exists under default `async-io` and accepts `std::os::unix::net::UnixStream` (same type as `UnixStream::pair()`), and Linux CI clippy verifies it after push. The `zbus` major-version comment at `src-tauri/Cargo.toml:101-103` stays valid. Result: `Cargo.lock` 33/23 changed lines (target updates plus `dirs-sys` → `windows-sys` 0.101.0 edge); `windows` 0.62.2 and `webview2-com` 0.39.1 unchanged; workspace tests 517+936+58 pass, clippy, fmt, custom-protocol build, and locked metadata pass.

### Task 4: Run frontend type-check

- Status: COMPLETED
- Depends On: 1
- Objective: TypeScript passes with the updated npm dependency tree.
- Steps:
  1. Run `bun run type-check` from the repo root.
  2. On failure, diagnose whether `@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, or `solid-js` 2.0.6 caused it; fix only update-related issues and record any deviation in the Decision Log.
- Validation: `bun run type-check` exits 0.
- Notes: All nine `@tiptap/*` packages must be 3.35.3 and both `@solidjs/web` and `solid-js` must be 2.0.6 before this check.

### Task 5: Run frontend lint and format check

- Status: COMPLETED
- Depends On: 1
- Objective: ESLint and Prettier pass with the updated npm dependency tree.
- Steps:
  1. Run `bun run lint` from the repo root.
  2. Run `bun run format:check` from the repo root.
  3. On failure, diagnose the rule/file; do not edit source unless the update caused it, and record a Decision Log entry for any source edit.
- Validation: `bun run lint` exits 0 and `bun run format:check` exits 0.
- Notes: None.

### Task 6: Run frontend unit tests

- Status: COMPLETED
- Depends On: 1
- Objective: Vitest unit tests pass with the updated npm dependency tree.
- Steps:
  1. Run `bun run test:run` from the repo root.
  2. On failure, diagnose whether the npm updates caused it; record any deviation in the Decision Log.
- Validation: `bun run test:run` exits 0.
- Notes: None.

### Task 7: Run local Windows E2E

- Status: COMPLETED
- Depends On: 1, 3
- Objective: The full local E2E lane passes on Windows/WebView2 with the npm, rusqlite, and zbus updates and the release binary built.
- Steps:
  1. Run `bun run test:e2e:local` from the repo root.
  2. Inspect the summary; confirm every spec file passes and no WebView2, unlock, save, or Windows-specific regression appears.
  3. On failure, diagnose first against the npm updates, `rusqlite` 0.44.0, or the dependency lockfile state; record any deviation in the Decision Log.
- Validation: `bun run test:e2e:local` exits 0 with no failing spec files.
- Notes: Takes minutes and builds the release binary; required for dependency-update scope.

### Task 8: Update CHANGELOG and create scoped dependency commits

- Status: COMPLETED
- Depends On: 2, 3, 4, 5, 6, 7
- Objective: One `### Internal` bullet records the updates, and separate scoped local commits exist for npm, Actions, Cargo, and changelog with the user's identity and no push.
- Steps:
  1. Add one bullet under `## [Unreleased]` → `### Internal` in `CHANGELOG.md` recording the dependency updates: npm prod group #462 (`@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, `solid-js` 2.0.6 in both lockfiles, `browserslist` 4.30.0, `dompurify` 3.5.2, `npmDepsHash` refreshed or deferral noted), GitHub Actions group #461, Cargo #460 (`zbus` 5.19.0 with `portal.rs` migration), #459 (`rusqlite` 0.44.0), and #458 (`rustix` 1.1.6). Keep the style of existing `### Internal` dependency bullets; do not edit released sections.
  2. Set `GIT_AUTHOR_NAME`/`GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_NAME`/`GIT_COMMITTER_EMAIL` to `Francisco J. Revoredo <fjrevoredo@gmail.com>` if not inherited from config. Stage only `package.json`, `bun.lock`, `package-lock.json`, and `nix/package.nix` (if changed); commit with message `Dependency Update: bump npm prod dependencies (#462)`.
  3. Stage only `.github/workflows/ci.yml`, `.github/workflows/codeql.yml`, and `.github/workflows/release.yml`; commit with message `Dependency Update: bump GitHub Actions group (#461)`.
  4. Stage only `Cargo.lock`, `crates/mini-diarium-core/Cargo.toml`, and `src-tauri/src/portal.rs`; commit with message `Dependency Update: bump zbus, rusqlite, and rustix (#460, #459, #458)`.
  5. Stage only `CHANGELOG.md`; commit with message `docs: record dependency updates (#458, #459, #460, #461, #462)`.
  6. Do not push; do not commit the plan file yet (Task 10 does that after marking `COMPLETED`).
- Validation: `git log --oneline -5` shows the four new commits above `8f7e3f5e`; `git show --stat` on each lists only its intended files; `git diff --check 8f7e3f5e..HEAD` exits 0; `git status --short` shows only the untracked plan file.
- Notes: No partial staging is needed because the commits touch disjoint files. If `npmDepsHash` was deferred, mention that follow-up in the npm commit body and changelog.

### Task 9: Clean up intermediate artifacts

- Status: COMPLETED
- Depends On: 8
- Objective: Discovery and validation scratch artifacts are removed, and only intended final files remain.
- Steps:
  1. Remove only temporary artifacts created for this task: `%TEMP%\zbus-5.19.0-inspect`, `%TEMP%\pr462-package.json`, `%TEMP%\dep-pr-selfcheck-npm`, any other `%TEMP%\dep-pr-*` directories created during this task, and any WSL `/tmp/fenmark-nix-*` directory created in Task 1. Check `git worktree list` and confirm no task-created worktree remains (the planning scratch worktree `D:/Repos/scratch/dep-pr-selfcheck-cargo` was already removed).
  2. Inspect `git status --short` and `git diff --stat`; confirm no source or unintended files changed and only the untracked plan file remains.
- Validation: `git status --short` shows only `?? docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md`; the listed scratch paths do not exist; `git diff --stat` is empty; `git worktree list` contains no task-created worktree path while pre-existing user worktrees remain untouched.
- Notes: Keep generated lockfiles and other user work untouched; never delete or stage unrelated user files or pre-existing worktrees listed by `git worktree list`.

### Task 10: Final verification and plan record

- Status: COMPLETED
- Depends On: 9
- Objective: Run the full pre-flight checklist, mark the plan `COMPLETED`, commit the plan file in a separate docs commit, and leave clean unpushed history.
- Steps:
  1. Run every item in `## Pre-flight Checks`; all local items must pass before marking the plan `COMPLETED`.
  2. Mark every task `COMPLETED` with `python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\plan-status.py" docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md set <task-id> "COMPLETED"`, update `Plan Status` to `COMPLETED`, record the actual final results in `## Final Verification`, and replace `## Approval Gate` with `Approved by the user on 2026-12-28.` (use the actual approval date).
  3. Stage only the plan file with `git add docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md`; run `python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md`, paste its clean output into `## Plan Self-Check`, re-stage the plan file, and rerun `check-plan.py` to confirm exit 0.
  4. Commit the plan file with message `docs: record completed open dependency PR 458 459 460 461 462 plan` using the user's identity; do not push.
  5. Confirm `git status --short --branch` shows a clean tree ahead of `origin/master` by five commits and `git log --oneline -6` lists the npm, Actions, Cargo, changelog, and plan commits above `8f7e3f5e`.
- Validation: every Pre-flight item passes after the final check-plan run is staged; `check-plan.py` exits 0 after the final plan edit and re-stage; `git status --short --branch` shows `master...origin/master [ahead 5]` with no file changes; `git log --oneline -6` lists the five commits; `git diff --check 8f7e3f5e..HEAD` exits 0.
- Notes: Hosted CI, Nix, Flatpak, remote E2E, and Linux `portal.rs` compilation remain pending until the user pushes; do not claim remote checks passed. PRs #458–#462 remain open and uncommented. Result: all local gates passed; commits `7c920e83` (npm), `7e9186ca` (Actions), `cce47685` (Cargo), `31f6fc70` (changelog), plus this plan commit; no push.

## Project Gates

- Follow `.agents/skills/runbooks/skills/apply-dependency-prs/ENTRY.md` and `procedures/npm.md`, `procedures/cargo.md`, and `procedures/actions.md`.
- Post-task checklist (`docs/best-practices/POST_TASK_BEST_PRACTICES.md`): dependency-update scope requires full tests, type-check, lint, formatting checks (`bun run format:check`, `cargo fmt --all --check`), backend clippy, local E2E, and a `### Internal` `CHANGELOG.md` entry; no TODO item applies.
- Commit contract: user identity only, no LLM author, no co-author, no push; do not close or comment on PRs without explicit user approval.
- Run commands as written from the repo root in PowerShell (root `CLAUDE.md` "Windows shells"); cargo commands use `--workspace` where required; `actionlint` receives explicit workflow paths.
- Tracked plan convention: the plan file stays in `docs/plans/` and is committed in a separate docs commit after completion; archive later per project convention.
- Linux-only `portal.rs` is not compiled on Windows; record its verification as source-inspected locally and pending Linux CI after push.

## Pre-flight Checks

- [x] `bun install --frozen-lockfile`
- [x] `bun run type-check`
- [x] `bun run lint`
- [x] `bun run format:check`
- [x] `bun run test:run`
- [x] `bun run test:e2e:local`
- [x] `actionlint .github/workflows/ci.yml .github/workflows/codeql.yml .github/workflows/release.yml`
- [x] `cargo test --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo fmt --all --check`
- [x] `cargo build -p mini-diarium --features custom-protocol`
- [x] `cargo metadata --locked --format-version 1 | Out-Null`
- [x] node lockfile check prints root version `0.11.0` and equal resolved+integrity counts
- [x] lockfile targets: `@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, `solid-js` 2.0.6, `browserslist` 4.30.0, `dompurify` 3.5.2 in both npm lockfiles; `zbus` 5.19.0, `rustix` 1.1.6, `rusqlite` 0.44.0, `libsqlite3-sys` 0.41.0, `sqlite-wasm-rs` 0.7.1 in `Cargo.lock`; `windows` 0.62.2 and `webview2-com` 0.39.1 unchanged
- [x] workflow pins match PR #461's 7 updates across the three workflow files
- [x] `git diff --check 8f7e3f5e..HEAD`
- [x] `git status --short --branch` shows a clean tree after the plan commit
- [x] `python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md` reports 0 errors (W001 until Task 10 stages the plan; after staging it exits 0)

## Decision Log

### DEC-001 — Accept `dirs-sys` → `windows-sys` 0.101.0 edge change

- Date: 2026-12-28
- Task: 3
- Decision: Accept the generated `Cargo.lock` change that moves `dirs-sys` 0.5.0's `windows-sys` edge from 0.61.2 to 0.101.0; keep `windows` 0.62.2, `webview2-com` 0.39.1, and `windows-sys` 0.61.2 in the lockfile.
- Rationale: The same edge change is in all three PR diffs and the fresh combined update reproduces it. `dirs-sys` requires `windows-sys >= 0.59.0`, and 0.101.0 is already in the graph from #423; no `windows-*` crate version changes, and the Windows backend checks pass.

### DEC-002 — Regenerate `Cargo.lock` without transient resolver downgrades

- Date: 2026-12-28
- Task: 3
- Decision: Restore `Cargo.lock` and `crates/mini-diarium-core/Cargo.toml` to HEAD, then replay the three updates in one clean sequence (`zbus --precise 5.19.0`, `rustix --precise 1.1.6`, manifest `rusqlite` `0.44`, `rusqlite --precise 0.44.0`); discard intermediate lockfile states that downgraded several unrelated `windows-sys` edges to 0.59.0 and one `syn` edge to 2.0.119.
- Rationale: The clean replay matches the planning scratch worktree and all three PR diffs. The final 33-insertion/23-deletion `Cargo.lock` diff has only the target crate updates plus the DEC-001 edge, with no unrelated downgrades.

## Final Verification

Task 10 ran the complete `## Pre-flight Checks` list after cleanup, and all local gates passed. `package.json` matches PR #462's 12 bumps; both npm lockfiles resolve `@tiptap/*` 3.35.3, `@solidjs/web` 2.0.6, `solid-js` 2.0.6, `browserslist` 4.30.0, and `dompurify` 3.5.2; `package-lock.json` is `0.11.0` with `977 977` resolved+integrity entries; `npmDepsHash` is `sha256-vfOnS577nHIMBJkH3GD5DnH/BDDe64QglVoiIfsM5nI=`; the three workflow files carry all 7 PR #461 pin updates and pass `actionlint`; `Cargo.lock` resolves `zbus`/`zbus_macros` 5.19.0, `rustix` 1.1.6, `rusqlite` 0.44.0, `libsqlite3-sys` 0.41.0, and `sqlite-wasm-rs` 0.7.1 with only the DEC-001 `dirs-sys` → `windows-sys` 0.101.0 edge change; `windows` 0.62.2 and `webview2-com` 0.39.1 are unchanged; `src-tauri/src/portal.rs` uses `Builder::async_io_unix_stream` at lines 173 and 186. Type-check, lint (0 errors, 37 warnings), Prettier, Vitest (146 files, 1848 tests), local Windows E2E (13/13 spec files), Cargo workspace tests (517 app with 1 ignored, 936 core, 58 crypto), clippy, rustfmt, custom-protocol build, locked metadata, `git diff --check 8f7e3f5e..HEAD`, and `check-plan.py` (0 errors, 0 warnings) pass. `CHANGELOG.md` has one new `### Internal` bullet under `## [Unreleased]`. Local commits above `8f7e3f5e` are `7c920e83` (npm), `7e9186ca` (Actions), `cce47685` (Cargo), `31f6fc70` (changelog), and the plan commit; no push. Hosted CI, Nix, Flatpak, remote E2E, and Linux `portal.rs` compilation remain pending until the user pushes; PRs #458–#462 remain open and uncommented.

## Approval Gate

Approved by the user on 2026-12-28 after plan self-check.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python "C:\Users\Francisco\.config\opencode\skills\manual-planning\scripts\check-plan.py" docs/plans/2026-12-28-integrate-open-dependency-prs-458-459-460-461-462-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-12-28

The earlier `W001` warning cleared once the plan file was staged for its completion commit; the final run after all task updates reports 0 errors and 0 warnings.

Self-check before implementation on 2026-12-28:

- Verified base commit `8f7e3f5e`, clean worktree, open PR metadata/diffs/labels, and current line references in `package.json`, `CHANGELOG.md`, `nix/package.nix`, Cargo manifests, `portal.rs`, and workflows.
- Verified `cargo update -p <crate>@<version>` fails in Cargo `1.95.0`; switched Task 3 to `cargo update -p <crate> --precise <version>`. A scratch worktree confirmed the combined Cargo result: target versions plus the shared `dirs-sys` → `windows-sys` 0.101.0 edge, with `windows` 0.62.2 and `webview2-com` 0.39.1 unchanged. The scratch worktree was removed.
- Verified npm/bun behavior in a temp copy: plain `npm install` and `bun install` leave `solid-js` at 2.0.5; `npm update solid-js @solidjs/web --package-lock-only --legacy-peer-deps` moves `solid-js` to 2.0.6 without changing `package.json`; `bun update solid-js` moves the lock to 2.0.6 and rewrites the range to `^2.0.6`, and restoring the range to `^2.0.4` plus `bun install` keeps 2.0.6. Task 1 steps were made deterministic.
- Verified WSL Ubuntu starts, is `x86_64`, and has `curl`; `actionlint` 1.7.12 passes the three current workflows; the `#461` release notes review now states that Signpath v3.3 has no GitHub release-note body.
- Verified `git worktree list` includes many pre-existing user worktrees; Task 9 cleanup now targets only task-created scratch paths and leaves pre-existing worktrees untouched.

## Execution Notes

- Start each session with `plan-status.py <plan> show`. Before stopping, check task statuses.
- Set task status with `plan-status.py <plan> set <id> "<STATUS>"` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from this plan, an unplanned problem is found, or a validation is deferred, never retrospectively.
- Keep task result `Notes` to at most 3 lines; use longer evidence in `## Final Verification`.
- Before approval, the `W001` warning is expected because the plan file is untracked until its completion commit in Task 10; `Tracking: tracked (by user request)` matches the project convention (`git ls-files docs/plans`). It clears once the plan file is staged for its completion commit.
