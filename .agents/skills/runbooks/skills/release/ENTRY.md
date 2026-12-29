---
name: release
description: Run an explicitly requested Fenmark release through verification and channel reporting.
---

# Agent-run release

Start only when the maintainer explicitly requests release of one version. Authority is scoped to that version by the root `AGENTS.md` release rule. Do not add agent attribution. Stop on a failed check and report the visible state. Never alter, delete, re-tag, or re-run a **published** release (retrying an unpublished promotion via `release-promote.yml` from `master` is permitted before `--draft=false`). Do not release a test tag.

Record the release commit SHA, RC run ID, tag SHA, workflow run IDs, checks, and channel links in the report. Long waits must not use slow polling or sleep loops; use reactive `gh run watch` background notifications (Idea K) or the harness's supported asynchronous waiting mechanism. Published-release recovery is a missing downstream dispatch or a new patch version.

## Resume

Inspect local and remote state before choosing a phase. Verify the outputs of every skipped phase: five version files, lockfile, both website pages, exactly one metainfo entry, dated CHANGELOG heading, release notes, and notification as applicable. Never run the bump twice or undo a date stamp.

| Visible state | Start |
|---|---|
| Unreleased heading, versions not bumped, no tag | P0 |
| Versions bumped, heading still Unreleased | P2 |
| Heading stamped and release notes present, not pushed | P3 |
| Pushed, CI or Nix not green | P3 wait / Nix loop |
| CI green, no tag | P4 (locate signed RC run via `gh run list --workflow release.yml --branch master --commit <sha>`, or dispatch `release.yml --ref master -f sign_windows=true` if absent) |
| Tag pushed, release workflow running or finished | P5 |
| Release published | P5 verification / P6 |

## P0 — Preflight and upfront approval (D6)

Run `bun run release:preflight -- --version X.Y.Z`. Stop if any check fails. `release-preflight.mjs` accepts local prep commits ahead of `origin/master` so prep fixes and the version bump land in one push (Idea I), and rejects remote divergence. Review the reported unreleased changes, open P0/P1/bug issues, and known channel blockers. The push identity must be verified separately from `gh` authentication; HTTPS push credentials cannot currently be verified, so use a verified SSH push remote. The push identity check runs `ssh` and `sh` only from trusted absolute paths (`C:\Windows\System32\OpenSSH\ssh.exe` and `C:\Program Files\Git\bin\sh.exe` on Windows, `/usr/bin/ssh` and `/bin/sh` elsewhere); a nonstandard installation sets `MINI_DIARIUM_SSH_EXECUTABLE` and `MINI_DIARIUM_SH_EXECUTABLE` to absolute paths. Record the exact HEAD and remote SHA.

Ask the maintainer for **conditional upfront approval** in one batch (Idea O / D6): target version, release notes preview, installed-app test tier (`quick-smoke` vs full), and permission to auto-tag and promote `vX.Y.Z` if CI, Nix, all smoke tests, and the final Partner Center check pass on the exact release commit SHA. **Strict invalidation rules:** any CI/Nix/smoke/Store failure, any unexpected file or SHA change on `master`, or any pending Partner Center submission immediately revokes upfront approval and requires a fresh go from the maintainer.

> **Future SignPath production note (TODO-0109):** Once `release-signing` replaces `test-signing`, SignPath Foundation terms require manual maintainer approval for every production release, and the signing step timeout must be raised above 600 s. The maintainer approves both signing requests (`.msi` and `.exe`) during the RC wave.

## P1 — Bump

Run `./bump-version.ps1 X.Y.Z` in PowerShell once. Independently verify the five files in the pre-release Step 3 table, `Cargo.lock`'s `mini-diarium` version, exactly one matching metainfo release, and the version on both `website/index.html` and `website/encrypted-journal/index.html`. Stop on any mismatch.

## P2 — Prepare

Run `pre-release` in autonomous mode; its entry defines the fixed style and notification choices. Retain the suggested but unapplied rewrites for P4. Run `bun run sync-languages`, `bun run validate:locales`, and `bun run website:build-static` in PowerShell. Confirm `latest-changelog.md` is nonempty and contains no `<!--`, `<template>`, or `REPLACE BEFORE TAGGING`. Run type-check, lint, frontend tests, and `cargo test --workspace`. Stop on failure.

## P3 — Review, commit, push, and parallel RC wave

Run `bun run release:preflight -- --version X.Y.Z --require-notes` to validate `latest-changelog.md` locally before pushing. Review the complete status and diff. Stage only expected release changes: version files, `Cargo.lock`, `package-lock.json`, CHANGELOG, `latest-changelog.md`, notification JSON, TODO and archive, README, metainfo, both website pages, and generated website output. Stop on an unexpected file. Commit `chore(release): X.Y.Z`, push `master`, and record the SHA.

Immediately dispatch the signed RC build on `master` in parallel with `ci.yml` and `nix.yml` (Idea G):

```bash
gh workflow run release.yml --ref master --field sign_windows=true
```

**Do not push any commit to `master` while the parallel CI/Nix/RC wave is running** (`ci.yml` uses `cancel-in-progress: true` and would cancel the active CI run). Watch `ci.yml`, `nix.yml` (when triggered), and `release.yml` reactively with `gh run watch` (Idea K). Record the `release.yml` RC run ID.

## P4 — Smoke tests, Partner Center check, and annotated tag

Run the requested installed-app tests from [installed-app-tests](../installed-app-tests/ENTRY.md) (default: **Quick release smoke** tier using the committed `quick-smoke` scripts and the CI Flatpak bundle artifact `mini-diarium-flatpak-x86_64` from `ci.yml`). Download RC installers from the recorded `rc_run_id` (`release-artifacts-windows`, `release-artifacts-macos`, `release-artifacts-linux`) and verify their `checksums-*.txt` SHA-256 digests. Do not give the maintainer a list of manual checks that an agent can do.

In parallel during the macOS smoke test, check Partner Center via the read-only REST API workflow on `ubuntu-latest` (< 1 min, Idea Q):

```bash
gh workflow run msstore-check.yml --ref master --field fail_on_pending=true
```

Verify the run logs report `Pending submission: none` and record the live package version. A pending submission is a STOP: report it and wait for the maintainer's decision. If the REST API workflow is unavailable or ambiguous, fall back to the signed-in browser (`chrome-devtools` MCP, read-only — never select **Start update**):

1. Open <https://partner.microsoft.com/en-us/dashboard/products/9PJFTX44ZS43/overview>. A **Start update** button and no open submission mean that nothing is pending.
2. Open <https://partner.microsoft.com/en-us/dashboard/apps/9PJFTX44ZS43/managepackages> and select **Show packages** to read the live version.
3. Close the tab that you opened.

If upfront P0 approval was not granted or was invalidated, show the maintainer the version, final SHA, RC run ID, CI and Nix state, smoke test results, full release notes, open P0/P1 issues, philosophy review, unapplied style rewrites, channel blockers, and Partner Center result, and wait for explicit go.

Once approved and all checks are green, recheck that remote `master` is still the exact approved SHA and that the tag and release are absent. Create an **annotated** tag `vX.Y.Z` at that SHA whose tag message records `rc_run_id` and all 5 verified SHA-256 digests (matching `checksums-*.txt`), then push only that tag:

```bash
git tag -a "vX.Y.Z" <approved-sha> -m "$(printf 'Release vX.Y.Z\n\nrc_run_id: %s\n%s\n' "$RC_RUN_ID" "$ALL_FIVE_SHA256_LINES")"
git push origin "refs/tags/vX.Y.Z"
```

Record the tag SHA. Pushing the annotated tag triggers `release-promote.yml` (~1–2 min).

## P5 — Promotion and website

Watch `release-promote.yml` for `vX.Y.Z` with `gh run watch`. Inspect the actual release state, assets, channel dispatches, and cleanup PR even if the workflow fails. If the release is still **unpublished** (`draft` or absent) because `release-promote.yml` failed before `--draft=false`, fix the issue on `master` (recovery checks out tooling from `master`), optionally dry-run with `gh workflow run release-promote.yml --ref master --field tag=vX.Y.Z --field verify_only=true`, and retry promotion with `gh workflow run release-promote.yml --ref master --field tag=vX.Y.Z` (permitted while unpublished; do not delete the tag). If the annotated tag message itself was malformed before publication, stop and ask the maintainer whether to bump a patch version or authorize replacing the unpublished tag. If already published and a downstream dispatch is missing, first verify no run exists for that tag, then dispatch only the missing workflow with `--ref master --field tag=vX.Y.Z` (adding `--field release_run_id=$RC_RUN_ID` for `msstore-publish.yml`).

Check that the release workflow started `benchmark-release.yml` for this tag. If it did not, start it by hand ([how](../../../../../benchmarks/AGENTS.md#add-a-snapshot-by-hand)). The run takes about 15 minutes; do not wait for it here. In P6, check that it published `vX.Y.Z` on the [report page](https://fjrevoredo.github.io/mini-diarium/benchmarks/), and report every action that is more than 10% slower than in the previous release and is not marked as noisy. A slow result or a failed snapshot does not stop the release.

Run `bun run release:verify -- --version X.Y.Z` and stop on failure. Then deploy the website yourself; do not ask the maintainer to do it. Never deploy before the release is public, because the page links to its files.

Run this in Git Bash. The 1Password item `fenmark-coolify-deploy` holds a deploy-only Coolify token for the website project. Never print its values.

```bash
FENMARK_DEPLOY_URL="$(opsa read 'op://cbgyjciur3uz42yf2xg7bvc3ii/dtrzhe6k5aq2js3uevfbuuszo4/deploy-url')" \
FENMARK_DEPLOY_TOKEN="$(opsa read 'op://cbgyjciur3uz42yf2xg7bvc3ii/dtrzhe6k5aq2js3uevfbuuszo4/credential')" \
node scripts/release-deploy-site.mjs --version X.Y.Z
```

The script queues the deployment and waits until the live page shows the version. If the item is missing or the token is refused (it expires), use the maintainer's signed-in browser (`chrome-devtools` MCP): in the Coolify panel open the website application, select **Redeploy** once, wait for **Success** on its **Deployment Logs** page, and close the tab that you opened. Change nothing else in the panel, and report that the token needs attention. Ask the maintainer only if both methods fail.

Run `bun run release:verify -- --version X.Y.Z --live-site`. Stop on failure. Once the live site verifies, dispatch `indexnow.yml`.

## P6 — Channels and report

Merge the Flathub update PR yourself when its test build (`flathub/build`) is successful, the manifest `commit:` is the commit that the tag points to, and the PR changes only the manifest and the two source lists. Before the merge, install the test build that the PR links and run the [Flatpak checks](../installed-app-tests/linux.md#flatpak) with it. Use `gh pr merge <n> -R flathub/io.github.fjrevoredo.mini-diarium --merge --match-head-commit <sha>`. Otherwise stop and report the difference.

Run `bun run release:channels -- --version X.Y.Z`. Runs without an explicit tag marker, including older runs, have unknown association and require manual investigation; do not infer that a dispatch is missing. Report GitHub, website, Homebrew, WinGet, Flathub, and Store as available, submitted / awaiting external review, awaiting maintainer, or failed, with evidence and run IDs. Store workflow status alone is not proof of publication; require Partner Center or public listing confirmation. Include skipped rewrites, failures, cleanup and Flathub PRs, and remaining smoke tests, announcements, Search Console, issues, and milestones.
