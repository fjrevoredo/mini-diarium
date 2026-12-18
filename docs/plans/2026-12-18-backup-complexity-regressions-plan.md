# Backup complexity regressions

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
- Template: simple
- Tracking: tracked (project convention)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-18 00:36 UTC
- State: Review fixes verified. All 28 scores cleared with the original baseline and the skipped-snapshot accessor is fully covered.
- Green / Red: 1112 Rust and 1590 frontend tests passed. Patch coverage 83.8%. Clippy and formatting passed.
- Next runnable: none
- Live environment: none
- Next IDs: Task 5; DEC-001
- Risks: Windows advisory reports 53 unchanged functions. Linux CI remains authoritative.
- Stop: done — All four tasks and review fixes complete.

## Context For A Clean Session

- Repository: D:/Repos/mini-diarium, master at e4173655 (git rev-parse HEAD).
- Stack: Rust workspace, cargo-crap 0.6.1 and LLVM coverage (.github/workflows/ci.yml:416-425).
- Evidence: GitHub Actions run 50188186897, job 154778399121. Download crap-delta and run `node scripts/check-crap-gate.mjs --report crap-delta.json`. Exit 1, 28 regressions across 802 functions. The table shows rounded scores only. Compare exact values with epsilon 0.01.

### Repository facts

| Function | Baseline | Linux score | Linux coverage | Local score after | Local coverage after |
|---|---:|---:|---:|---:|---:|
| mod.rs:289 apply_retention | 5.0292 | 6.0360 | 90.0% | 4.8732 | 62.1% |
| mod.rs:175 create_snapshot | 7.0000 | 11.0000 | 100.0% | 6.2674 | 80.5% |
| mod.rs:335 list_snapshots | 1.0000 | 2.0000 | 100.0% | 1.0000 | 100.0% |
| store.rs:477 vacuum_into | 3.0000 | 3.2622 | 69.2% | 2.2560 | 60.0% |
| config.rs:278 is_valid_db_filename | 12.0000 | 13.0000 | 100.0% | 10.1493 | 88.6% |
| config.rs:324 journal_db_paths | 2.0000 | 3.0000 | 100.0% | 2.0000 | 100.0% |
| auth_directory.rs:10 change_diary_directory_inner | 21.2097 | 38.4010 | 73.6% | 13.3516 | 87.2% |
| auth_directory.rs:145 change_diary_directory_with_auto_lock_inner | 8.0123 | 13.0344 | 94.1% | 6.7558 | 72.4% |
| auth_journals.rs:187 add_journal_inner | 8.0000 | 12.0000 | 100.0% | 6.3951 | 77.8% |
| auth_journals.rs:117 get_active_journal_id | 2.0000 | 12.0000 | 0.0% | 2.0000 | 0.0% |
| auth_journals.rs:382 remove_journal | 12.0000 | 72.0000 | 0.0% | 2.0000 | 0.0% |
| auth_journals.rs:342 remove_journal_inner | 12.6189 | 13.6154 | 84.6% | 10.5360 | 73.3% |
| auth_journals.rs:40 startup_journal_paths | 3.0512 | 5.2527 | 78.4% | 3.0018 | 94.1% |
| auth_journals.rs:426 switch_journal_inner | 6.0000 | 7.0000 | 100.0% | 6.0000 | 100.0% |
| backup.rs:302 delete_backup_inner | 6.0000 | 7.0000 | 100.0% | 4.0000 | 100.0% |
| backup.rs:120 list_backups_unauthenticated | 12.0000 | 20.0000 | 0.0% | 2.0000 | 0.0% |
| backup.rs:451 restore_backup_inner | 7.0000 | 8.0000 | 100.0% | 6.0000 | 100.0% |
| backup.rs:338 reveal_backups_folder | 12.0000 | 42.0000 | 0.0% | 12.0000 | 0.0% |
| backup_inspect.rs:82 check_backup_credentials_inner | 2.0000 | 3.0000 | 100.0% | 2.0000 | 100.0% |
| backup_inspect.rs:191 list_backup_entries_inner | 4.0000 | 6.0131 | 92.9% | 4.0000 | 100.0% |
| backup_inspect.rs:223 list_backup_entries_with_status_inner | 5.0000 | 7.0061 | 95.0% | 1.0000 | 100.0% |
| backup_inspect.rs:405 load_auto_key | 30.0000 | 42.0000 | 0.0% | 5.0407 | 88.2% |
| backup_inspect.rs:132 open_backup_readonly_inner | 8.0000 | 9.0000 | 100.0% | 7.6022 | 76.9% |
| backup_inspect.rs:294 restore_entries_from_backup_inner | 10.0579 | 12.1554 | 89.7% | 5.8302 | 67.9% |
| backup_triggers.rs:220 snapshot_after_unlock | 1.0983 | 2.0710 | 73.9% | 1.0103 | 78.3% |
| backup_triggers.rs:52 snapshot_blocking | 4.0219 | 4.0741 | 83.3% | 2.0055 | 88.9% |
| backup_triggers.rs:147 take_connection_and_snapshot | 3.0000 | 5.0000 | 100.0% | 2.0379 | 78.8% |
| log_capture.rs:235 path_start_len | 7.0000 | 15.0022 | 97.9% | 4.0000 | 100.0% |

### Hard constraints

1. Preserve the baseline, thresholds, analyzer inputs and function identities. Changing them hides regressions.
2. Keep lock order, journal and store validation, privacy, fail-closed migration and restore, and move ordering. Weakening any can expose or lose data (SECURITY.md).
3. Use disposable fixtures. Never touch real journals.

## Goal

Resolve all 28 entries without introducing new violations. Prefer single owners of invariants and focused regression tests.

## Scope

The functions above, their callers and regression tests.

## Non-Goals

No release, baseline refresh, IPC redesign or unrelated cleanup.

## Assumptions

Local results are advisory. Linux CI is authoritative (docs/best-practices/CI_BEST_PRACTICES.md).

## Open Questions

None.

## Tasks

### Task 1: Core storage and privacy

- Status: COMPLETED
- Depends On: none
- Objective: Core storage and privacy.
- Steps:
  1. Unify validated names and retention inputs. Exercise I/O failures. Separate path framing from recognition.
- Validation: cargo test -p mini-diarium-core and log_capture tests.
- Notes: Snapshot creation now records the write result in the manifest, shares best-effort saves with verification, and chooses retention through the backup context. Listing reconciles the files already read. Core and log-capture tests passed.

### Task 2: Journal transitions

- Status: COMPLETED
- Depends On: 1
- Objective: Journal transitions.
- Steps:
  1. Resolve moves once, remove temporary mutexes, and centralize selection and removal decisions.
- Validation: cargo test -p mini-diarium --lib auth.
- Notes: Removed the temporary path mutexes. A move now rechecks the full selection under the backup lock and publishes only after persistence. Added tests for a changed selection, a registered move, startup overrides and both removal paths.

### Task 3: Backup operations

- Status: COMPLETED
- Depends On: 2
- Objective: Backup operations.
- Steps:
  1. Share scoped access to selected files and inspected handles. Keep commands thin and test their logic without a window. Consolidate automatic snapshot decisions.
- Validation: cargo test -p mini-diarium --lib backup.
- Notes: One guard now holds the store selection through snapshot operations. Status and restore share inspection-before-database locking. Regression tests cover blocked stores, invalid device keys and poisoned locks.

### Task 4: Cleanup and verification

- Status: COMPLETED
- Depends On: 3
- Objective: Cleanup and verification.
- Steps:
  1. Update CHANGELOG.md with the internal refactor. Inspect the whole delta, compare every original name, check new functions and remove scratch artifacts.
- Validation: Run pre-flight checks and record any remaining CI dependency.
- Notes: The full pre-commit checks passed with the Windows advisory recorded below. All 1,112 Rust tests and 1,590 frontend tests passed.

## Project Gates

- Keep ci/crap-baseline.json and gate scripts unchanged.

## Pre-flight Checks

- [x] `cargo test --workspace`
- [x] `cmd.exe /c bun run pre-commit`
- [x] `git diff --check`

## Decision Log

Keep the deployed Linux baseline unchanged and compare the original 28 file and function pairs individually. The local Windows coverage report also flags functions outside this change. Check those functions against the source commit separately and retain the full local verdict.

## Final Verification

All 28 original file and function pairs are present and within the original limits on Windows. The comparison used full precision and the original 0.01 tolerance. No new function exceeds 30. The highest score for a helper introduced here is 7.1429.

The repository-wide Windows advisory still flags 53 functions. Each remaining flagged function body matches e4173655, but changes to callers can affect coverage even when the body is unchanged. Local coverage differs from the Linux run, so only another Linux CI run can establish the blocking verdict. The baseline Git blob remains 6a38b47937200a2e804e42b22b28aa5a49147687. No policy, threshold, analyzer or exclusion changed.

## Approval Gate

Approved by the maintainer on 2026-12-18 with the explicit instruction to create and execute the plan.

## Plan Self-Check

```
python .agents/skills/manual-planning/scripts/check-plan.py <plan> --strict
0 error(s), 0 warning(s)
```

Run: 2026-12-18

## Execution Notes

Compared the original Linux delta with the final local delta using normalized repository-relative file paths and function names. Verified the baseline against HEAD and checked the complete patch for whitespace errors.


The pre-push review found a lost call to SnapshotOutcome::created on skipped snapshots. The repeated-unlock test now checks the accessor directly and both outcomes have coverage. The review also found that a matching saved ID could bypass a poisoned selection lock. The removal path now reads live state first. A regression test verifies that neither auto-lock nor a config write occurs on that failure.
