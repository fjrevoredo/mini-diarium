---
name: installed-app-tests
description: Agent-driven tests of the real installers on macOS, Linux, and Windows, for behavior that CI and the E2E suite do not cover.
---

# Installed-app tests

An agent does the tests that look manual: it drives the app from the real installer. There are three tiers:

- **Quick release smoke (default for standard releases):** see [Quick release smoke](#quick-release-smoke). Runs the committed `quick-smoke` scripts on macOS, Windows, and Linux (using the CI Flatpak bundle artifact `mini-diarium-flatpak-x86_64`).
- **One critical feature on every system:** see [Test one feature](#test-one-feature).
- **The final commit of a major/risky release:** the full [procedure](#procedure).

- [checks.md](checks.md): what to test, and the result that is correct
- [windows.md](windows.md), [macos.md](macos.md), and [linux.md](linux.md): how to do it accurately on each system

## Rules

1. **Test the installers of one exact commit**, not a local build. Record the commit, the workflow run, and the SHA-256 of each file.
2. **Never touch real data.** Always set `MINI_DIARIUM_APP_DIR` to a test folder. If the app starts without it, quit immediately and report it. If Fenmark already runs, ask before you close it.
3. Use invented text and a throwaway password. Delete only what you made.
4. Test only: no code change, commit, tag, or issue. Report a fault with its steps.
5. Do not change security settings, edit the macOS permission database, or type a password of the maintainer. A permission question is for the maintainer.
6. Do not run the repeated `external_backups` tests (procedure, step 4) at the same time as the app tests. The load changes the timing.

## Quick release smoke

Fast (~1–6 min per OS) repeatable smoke tier using the committed scripts in `scripts/` and valid fixture image (`scripts/fixtures/valid-test-image.png`). Run all three platforms in parallel as soon as each RC artifact lands:

1. **macOS (critical path):** Download `release-artifacts-macos` from the RC run, verify `checksums-macos.txt`, extract `Fenmark.app`, and run `scripts/macos/quick-smoke.sh` (verifies `lipo -archs` == `x86_64 arm64`, `codesign --verify --deep --strict`, launch with `MINI_DIARIUM_APP_DIR`, journal create, entry + valid PNG insert, lock/unlock, backup, statistics, screenshot).
2. **Windows:** Download `release-artifacts-windows` (or `-unsigned` for non-release tests), verify `checksums-windows.txt`, unpack the MSI (`msiexec /a`, or 7-Zip fallback if `msiexec` returns 1618 — the binary inside is named `Path`), launch via `scripts/windows/start.ps1`, and run `node scripts/windows/quick-smoke.mjs 9333 <out-dir>`.
3. **Linux / Flatpak:** Download the `mini-diarium-flatpak-x86_64` artifact from `ci.yml` on `master` (or `release-artifacts-linux` from the RC run), install/unpack it, start `scripts/linux/display.sh`, and run `python3 -B scripts/linux/quick-smoke.py <profile>`.

## Test one feature

1. Write the checks for the feature before you start an app: the user steps, the correct result, and what must happen on an error, a cancel, a lock during the work, and a restart. Add the checks from [checks.md](checks.md) that the feature touches.
2. Find the code that differs for each system (`#[cfg(windows)]`, `#[cfg(target_os = "macos")]`, `src-tauri/src/screen_lock.rs`, native dialogs, paths). A check can have a different correct result on each system.
3. Get the installers and prepare the machines (steps 1 and 3 of the procedure). For an unmerged branch, dispatch the workflow with `--ref <branch>`.
4. Give the same checks to one agent on each system, with the rules above and the platform file. The systems can run at the same time.
5. Combine the reports in one table: one row for each check, one column for each system.
6. Add a new check to `checks.md` if later changes can break it. Put a method that you found, or a trap, in the platform file.

## Procedure

1. **Get the installers.** The Release workflow builds test installers and publishes nothing:
   `gh workflow run release.yml --ref master -f sign_windows=false` (or `sign_windows=true` for signed RC builds). Then
   `gh run download <run> -n release-artifacts-macos` (or `-linux`, `-windows` for signed RC builds, `-windows-unsigned` for unsigned test builds), and check `checksums-*.txt`.
2. **Get the previous release** from GitHub. It is necessary for the upgrade test, and to find out if a fault is new.
3. **Prepare the machine** as the platform file says. Check that the maintainer does not need the machine, and that no other agent updates it.
4. **Run the automated tests** on the same commit on that machine: the routine checks in [Commands](../../../../../AGENTS.md#commands), without the commands that have side effects. On Windows and Linux, also run `bun run test:e2e` and `bun run test:e2e:stateful`. Then repeat the backup folder tests, four processes at a time (Bash or zsh):
   `seq 20 | xargs -P 4 -I{} cargo test -q -p mini-diarium external_backups`
5. **Do the checks** in [checks.md](checks.md). Also read the version section of `CHANGELOG.md`: each user-facing line needs a result or an automated test that covers it.
6. **Compare.** Do the steps of each suspected fault again in the previous release. Repeat a check after you correct a fault of your own tool, and do not report it as an app fault.
7. **Clean up.** Stop your processes, eject your disk images, and set changed preferences back. Keep the logs.

## Report

First line: `<system> <commit>: PASS`, `FAIL`, or `INCOMPLETE`. Then:

- one table with check, result, and evidence (a count, a hash, a log line, or a screenshot that you looked at)
- each fault with its steps, if it is new, and if it must stop the release
- all that is **NOT TESTED**, with the reason. Code reading is not a test.
- what a person must still do

The agent that asked for the test checks the evidence before it tells the maintainer the result. `FAIL` does not always stop a release: the maintainer decides that.

## A new commit after the test

A commit that changes only dates, documentation, or TODO items does not need a repeat, if the maintainer agrees, CI is green, and the diff proves it. A change to program code, dependencies, or packaging needs new installers and at least the related checks.
