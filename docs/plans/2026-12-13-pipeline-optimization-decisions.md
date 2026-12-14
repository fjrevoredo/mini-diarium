# Decision Log: pipeline optimization

Companion to `docs/plans/2026-12-13-pipeline-optimization-plan.md`.

### DEC-001 — Archive Unused Public Assets and Keep Codecov `after_n_builds: 2`

- Date: 2026-12-13
- Task: planning
- Decision: Move unused `public/` assets (`demo.gif`, `promotional/`, `logo-transparent*.png`, `tauri.svg`, `vite.svg`) into `docs/archive/assets/`, and keep `codecov.yml:3` (`after_n_builds: 2`) unchanged by running both fast test jobs (`test-frontend` and `test-backend`) on all app-code PRs while skipping both on docs/website-only PRs.
- Rationale: `docs/archive/assets/` already exists in the repo; keeping both fast test jobs adds 0s to wall clock once builds run in parallel (~8-10m) and avoids Codecov `carryforward` status flicker.

### DEC-002 — Vitest 5s timeouts under CPU load are pre-existing

- Date: 2026-12-13
- Task: 1.3
- Decision: Accept Task 1.3 on the isolated green run (1401/1401).
- Rationale: The first cold test:run (180s) had 1 failure whose name was not captured. The isolated rerun passed. Four concurrent runs produced 5-10 failures each; the sampled errors were 'Test timed out in 5000ms', in tests that read nothing from public/. Load is the likely, not proven, cause of the first failure.

### DEC-003 — Add window.confirm and window.alert to the shared test setup

- Date: 2026-12-13
- Task: 1.6
- Decision: Define both in src/test/setup.ts when the DOM lacks them, instead of editing the assertions in BackupsPanel and PreferencesDataTab tests.
- Rationale: All 19 happy-dom failures cleared with this one change: happy-dom has neither function, and vi.spyOn needs one to replace.

### DEC-004 — happy-dom gain is about 10% warm locally, not 68%

- Date: 2026-12-13
- Task: 1.6
- Decision: Keep the switch, because all validations pass, and measure Frontend tests on CI in Task 1.7 before counting any saving.
- Rationale: Alternated wall times of test:coverage: happy-dom 33.5 / 36.2 / 34.6s, jsdom 87.5 (cold) / 39.4 / 38.3s. The 127.4s baseline was probably a cold or loaded run. Line coverage is identical (6217/6933, no line lost).

### DEC-005 — happy-dom reverted

- Date: 2026-12-13
- Task: 1.6
- Decision: Vitest keeps jsdom as the default environment. The maintainer approved the revert of b87e4016 on 2026-12-13.
- Rationale: No visible gain on CI (79 s against 60-95 s on master) and about 10% locally (DEC-004). It needed two test shims and a jsdom exception. DEC-003 no longer applies.

### DEC-006 — New task: only master saves the Flatpak cache

- Date: 2026-12-14
- Task: 2.7
- Decision: Add Task 2.7 to Milestone 2. The maintainer approved it on 2026-12-14.
- Rationale: Each open PR saves a Flatpak cache of about 0.87 GiB, which the daily cleanup deletes only after the PR is closed. Four or five open PRs can reach the 10 GiB limit.

### DEC-007 — Start Milestone 2 before the warm E2E measurement

- Date: 2026-12-14
- Task: 1.7
- Decision: The maintainer said on 2026-12-14 to start Milestone 2 now. The warm Build (Linux) and E2E times of Task 1.7 step 4 are deferred until packages.microsoft.com works again.
- Rationale: Phase 1 is merged, the full master run passed, and the Linux CRAP gate is clean. Only an external outage blocks the rest of the measurement.

### DEC-008 — Flatpak cache off instead of master only

- Date: 2026-12-14
- Task: 2.7
- Decision: Task 2.7 turns the Flatpak build cache off. The maintainer chose this on 2026-12-14. It replaces the master-only choice in DEC-006.
- Rationale: An exact cache hit saved only 11 s of 374 s in one comparison, and each copy uses about 0.87 GiB.

### DEC-009 — Cause of the E2E start delays: portal activation without a display

- Date: 2026-12-14
- Task: 2.1
- Decision: Install the E2E packages with --no-install-recommends and add xauth by name, so that no xdg-desktop-portal package is installed. NO_AT_BRIDGE is not needed.
- Rationale: GTK waits 25 s and tao 5 s for a portal that systemd cannot start without the Xvfb DISPLAY. Without the portal packages, both calls fail at once. dbus-run-session also removes the delay, but it keeps the portal running and adds a wrapper. xauth is only a recommended package of xvfb, and xvfb-run needs it. NO_AT_BRIDGE=1 alone changed nothing.

### DEC-010 — Close Milestone 1 with the total cache target not reached

- Date: 2026-12-14
- Task: 1.7
- Decision: Milestone 1 is complete, but the exit criterion of less than 5 GiB for all caches is not met (9.4 GiB). The warm wall time is an estimate from the longest job chain (19:50).
- Rationale: Master uses 4.3 GiB. Open PRs use the remaining 5.1 GiB, mostly Flatpak build caches, and the cleanup workflow deletes only the caches of closed PRs. Task 2.7 removes the Flatpak cache.

### DEC-011 — Accept pre-commit at 114-126 s instead of <100 s

- Date: 2026-12-14
- Task: 2.5
- Decision: Keep the parallel static wave and do not run Vitest and the Rust tests at the same time to reach the target.
- Rationale: About 106 s of the 126 s run are Vitest, the Rust test compile and the Rust tests, which the plan keeps in sequence because overlap causes UI test timeouts (DEC-002). Another session used the machine during the measurement, which can also add time.

### DEC-012 — Deviations in the CI restructure

- Date: 2026-12-14
- Task: 2.3
- Decision: cache-targets stays false without a benchmark. check:ui-errors is not added to CI. There is no scripts filter, because lint-frontend always runs the script tests. The outputs run_build_linux and run_e2e are one output named e2e.
- Rationale: Only master saves caches, and PR builds use another release profile, so PR builds cannot use target caches from master; the caches would also use the quota that Task 2.7 frees. check:ui-errors needs rg and reports success when rg is missing, so a green result would prove nothing. The two outputs had the same condition.

### DEC-013 — Live CI validation of Tasks 2.2, 2.3, 2.4 and 2.7 is deferred to Task 2.6

- Date: 2026-12-14
- Task: 2.3
- Decision: The four tasks stay IN PROGRESS until the Phase 2 PR and the master run confirm their CI criteria. Task 2.6 starts before they are COMPLETED.
- Rationale: The criteria need a pushed branch, and the push needs the maintainer's confirmation in Task 2.6 step 3.

### DEC-014 — Repair the focus move in the app inside the Phase 2 PR

- Date: 2026-12-14
- Task: 2.6
- Decision: PR 425 also contains an app fix: after unlock, the automatic editor focus stops at the first key or pointer press and moves the DOM focus in one frame.
- Rationale: The E2E failure was an app bug, not a test problem. The trace (run 49188010066) showed the auto-focus frame up to 1.9 s late, and TipTap's focus command one more frame later, still pending after the title was typed. The rejected snapshot password of run 49184021688 is not explained by this trace; the spec reports the typed length if it occurs again.

### DEC-015 — Start Milestone 3 on a stacked branch

- Date: 2026-12-14
- Task: 3.1
- Decision: Milestone 3 starts before PR 425 is merged, on explore/pipeline-optimization-phase-3. After the merge of PR 425 (8db8ce36) the branch moved onto master, so its PR has master as base.
- Rationale: The maintainer asked not to wait for the approval of Milestone 2. A PR with master as base also runs ci.yml and nix.yml, which a stacked PR does not.

### DEC-016 — Sign only on request in a manual release run

- Date: 2026-12-14
- Task: 3.2
- Decision: release.yml has the input sign_windows (default false). A tag push always signs.
- Rationale: A manual test run must not create SignPath requests by accident.

### DEC-017 — Defer the live checks of the release, store and Nix workflows

- Date: 2026-12-14
- Task: 3.1, 3.2, 3.4
- Decision: The dispatch runs of release.yml and msstore-publish.yml happen in Task 3.5. The cold and warm runs of nix.yml happen on the Phase 3 PR. The crane evaluation waits for the warm Nix time.
- Rationale: The dispatches need the maintainer's confirmation. Local checks: the run checks of the download script reject a bad ID, a wrong workflow and a wrong commit; the filtered source tree passes postinstall, vite build and cargo check.

### DEC-018 — db_bench cannot finish in 35 s

- Date: 2026-12-14
- Task: 3.3
- Decision: The 35 s limit for db_bench is dropped. Criterion's warm-up and measurement times do not change.
- Rationale: Each of the 13 db benchmarks needs at least 8 s (3 s warm-up, 5 s measurement), so the minimum is 104 s. It was 184 s on CI before the change and takes 152 s locally after it. Shorter times would change the measured statistics. There are now 26 benchmark names, not 18; all 26 are present.

### DEC-019 — One-time steps in the benchmark trend

- Date: 2026-12-14
- Task: 3.3
- Decision: The thin LTO profile and the device-key setup are accepted as one-time steps in the trend.
- Rationale: With the password setup, the Argon2id memory work leaves cold CPU caches before each measured call. Local result: db_insert_entry 58 us to 18 us, db_delete_entry 96 us to 40 us. The steps go down, so the 200% alert does not fire.

### DEC-020 — Keep .agents out of the Nix source

- Date: 2026-12-14
- Task: 3.4
- Decision: scripts/sync-skills.js skips when .agents/skills does not exist, and nix/package.nix excludes .agents.
- Rationale: An edit to a skill must not rebuild the package. A unit test covers the skip.

### DEC-021 — The Nix cache action downloads an unpinned program

- Date: 2026-12-14
- Task: 3.4
- Decision: The action is pinned by SHA, but it downloads the current stable magic-nix-cache program and sends an anonymous check-in to install.determinate.systems. diagnostic-endpoint is empty, which turns off the diagnostics upload.
- Rationale: The job has read-only contents permission, no secrets, and publishes nothing. The vendor publishes no checksum file for the program, so a hash lock is not available.

### DEC-022 — Remove magic-nix-cache-action and do not use crane

- Date: 2026-12-14
- Task: 3.4
- Decision: nix.yml gets no Nix cache, and nix/package.nix stays on buildRustPackage. This replaces DEC-021 and the 3-5 minute warm target. The tighter source filter stays.
- Rationale: The action saved no derivations. Run 49193791967 uploaded nothing, and run 49194919117 built all 409 derivations again (8:37 and 9:40). The cause in the action is not known. A working cache would also help little: the workflow runs only for changes to package-lock.json, the Nix files or itself, and a change to package-lock.json rebuilds the one derivation that takes about 8 minutes. crane could reuse the compiled dependencies, but it needs a working cache and a part of the shared quota. The filter works: both runs have the same mini-diarium derivation, although the second commit changed benchmarks/ and docs/.

### DEC-023 — Accept a benchmark run of about 9 minutes

- Date: 2026-12-14
- Task: 3.5
- Decision: The 5.5 minute target for benchmark.yml is dropped. The benchmark list and the Criterion times do not change.
- Rationale: With a full cache hit the run takes 8:42 (run 49232304106). It was 10:01 before Phase 3 and 12.3 minutes in the plan's baseline. The 26 benchmarks alone need almost 5 minutes. Shorter Criterion times would reach the target but change the measured statistics. After a change of Cargo.lock the cache does not match fully, and the run takes 12:13 (run 49230068610).

### DEC-024 — Keep one macOS runner for the release build

- Date: 2026-12-14
- Task: 3.2
- Decision: The macOS release job stays on one runner with the universal target. The plan's gate asks for a split above 14 minutes, and the job took 14:08 (run 49230159442).
- Rationale: The result is 8 seconds above the limit, from one run. The Windows job took 12:19 in the same run, so a split can shorten the workflow by less than 2 minutes. It needs a second macOS runner, a `lipo` step, and a new signature on the combined app.
