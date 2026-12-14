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
