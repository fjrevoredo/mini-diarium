# Fenmark journal integrity and privacy

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.1
- Template: simple
- Tracking: untracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-27 05:54 UTC
- State: All 10 tasks COMPLETED locally (9 atomic commits, 5e3d7630..71e94ace); not pushed or released.
- Green / Red: not recorded
- Next runnable: None
- Live environment: none
- Next IDs: Task 11; DEC-001
- Risks: none
- Stop: done

## Context For A Clean Session

- Repository: D:/Repos/mini-diarium, master at 45437cba. Run git status -sb and git rev-parse HEAD before editing. The [runtime review](../explorations/2026-12-27-fenmark-repository-review.md#runtime-validation--windows-11-27-december-2026) was initially untracked. Preserve it.
- SolidJS, TipTap, Rust workspace, Tauri v2, SQLite. Verify installed sources and versions from package-lock.json and Cargo.lock before configuring integrations. Run bun run agent:doctor. Exact build, lint and test commands appear under Pre-flight Checks.
- [Autonomous contract](./2026-12-27-fenmark-journal-integrity-and-privacy-autonomous.md) owns execution history. Task numbers map to the IDs in Notes. Use python "$HOME/.agents/skills/autonomous-planning/scripts/plan.py" recover with the contract path on resume. Use its brief and latest revision for start, pass, hold and close. Mirror status here with the repository plan-status.py. Reconcile any interrupted update against recorded evidence before continuing.
- Baseline evidence at D:/Repos/scratch/fm-evidence-1227 on the Windows machine includes probes.patch, checks3.log and validation.mjs. Run git apply --check against the patch in a clean disposable checkout. Review it before use. Its tests pass on defects. Port the scenarios to permanent tests with safe assertions and verify red before green. Never ship the probes. If unavailable, reconstruct from the review and checks below.

### Clean-session handoff

Start in the original checkout. Before isolating implementation, locate both plan files and the review, including untracked files. Use the original absolute paths as the single authoritative ledger and handover. Record the implementation checkout, base SHA and baseline status there. A new worktree omits untracked files. Never create divergent ledger copies. Keep the implementation checkout available for handoff while it contains the only copy of changes.

Treat an explicit request to execute this plan as approval for the local scope. Record it here, set the plan status to APPROVED then IN PROGRESS, and run the autonomous checker's recover command before recording events. First tackle Undo. Config can proceed if Undo is held. All three P0 proofs must pass together before P1. Use a single writer. On resumption verify the actual implementation checkout and rerun affected checks after changes.

### Repository facts

| Fact | Evidence |
| --- | --- |
| Review baseline d65334b5 predates dependency updates | git diff --stat d65334b5 45437cba |
| Desktop reproduction requires sandbox identity and ownership checks | .agents/skills/tauri-agent-dev/SKILL.md §Start A Session |
| Priorities and evidence | Runtime review §A through §G |

### Hard constraints

Use synthetic journals only in an isolated checkout. No real profile, secrets in evidence, plaintext scratch attachments, remote publication or release. Preserve current reset backup policy. No general search redesign or full PDF scaling project. Prefer Undo first. Config is independent. Finish Undo, Config and Creation together before any P1 work. Mirror each start, pass, hold and stop in the manual plan via plan-status.py. Run the full pre-flight list at final verification. Use one writer. After two failed repair hypotheses hold that outcome and continue independent tasks. On interruption recover the ledger and inspect files and running jobs before retry. Missing tools or credentials never justify bypassing a required check. Use separate synthetic copies because reset and move can destroy files. If a probe unexpectedly touches an unowned location, stop the affected work immediately and preserve evidence.

## Goal

Prevent cross-entry corruption and local-key loss first, then eliminate the confirmed reset, move, PDF, delayed paste and OS-lock failures in the Windows runtime review.

## Scope

- Review A–G, related prevention tests, corrective documentation and integrated verification.

## Non-Goals

- Review H performance redesign, new recovery credentials, changing reset policy or implementing deletion Undo.

## Assumptions

- The Windows baseline can be replayed with the sandbox skill. Confirm with bun run agent:doctor and a sandbox probe. If blocked, continue independent tests and record outstanding platform checks.

## Open Questions

None.

## Tasks

### Task 1: P0 · Isolate editor history

- Status: COMPLETED
- Depends On: none
- Objective: Undo and Redo affect only the selected logical entry. A draft keeps its history when it receives a database ID.
- Steps:
  1. Reproduce A in a fresh sandbox on the implementation baseline. Inspect installed StarterKit, setContent, ProseMirror history and the SolidJS lifecycle before choosing how to reset history. Give DiaryEditor and EditorPanel a document generation independent of HTML equality and database ID allocation.
  2. Reset history and selection on actual document replacement, including reload and restore. Preserve ordinary undo and existing pending save acknowledgements. Cover equal HTML, two blank days, same-day navigation, read-only entries and draft promotion.
- Validation: Use real TipTap plus the desktop. Seed distinct A and B, navigate A to B, press Ctrl+Z before editing, wait past debounce and inspect both rows. Edit B, undo and redo locally, restart the process and compare IDs, titles and exact bodies. No foreign content, new blank-day row or lost draft history.
- Notes: Undo. Review A · src/components/editor/DiaryEditor.tsx:357–387 and src/components/layout/EditorPanel.tsx:151–175. TODO-0175 concerns deletion and is separate.

### Task 2: P0 · Preserve registrations and local keys

- Status: COMPLETED
- Depends On: none
- Objective: An unreadable, malformed, missing or stale existing configuration cannot be overwritten by defaults. Concurrent updates retain all unrelated fields.
- Steps:
  1. Inventory every config writer and its caller using rg in core and src-tauri. Put the full read, validation, mutation and atomic replacement under one serialization boundary. Check process ownership and lock ordering. Preserve explicit first initialization and legacy migration.
  2. Route switch, rename, registration, move, backup preferences, migration and key cleanup through it. Reject missing or ambiguous IDs and mismatched paths, propagate errors and publish state only after persistence. Keep permissions and rollback protections.
  3. Audit fallback reads including JournalPaths::build in src-tauri/src/commands/auth/mod.rs:49. Preserve external backup selection on read failure. Document the order for configuration, paths, backup_ops and db across crates. Preserve backup_ops before db and never call back into app locks from a core configuration transaction.
- Validation: Replay B with two journals and one denied second read. If the second read is eliminated, inject at the remaining read and prove the fault fired. Require failure with byte-identical config and unchanged selection, then reopen both journals and a previous backup. Race rename with preferences, simulate invalid JSON and failed replacement, and confirm first-run creation still works. Force an external-store lookup failure and verify the prior selection survives. Bound concurrent tests with timeouts to detect lock inversion.
- Notes: Config. Review B · crates/mini-diarium-core/src/config.rs:75–79, 599–637, 814–857. Strict preference reads still need serialization.

### Task 3: P0 · Recover interrupted local creation

- Status: COMPLETED
- Depends On: 2
- Objective: After interruption a local journal either reopens with its original credential or offers a safe retry without replacing any pre-existing file or key.
- Steps:
  1. Bind the attempt to the selected registration and path. Stage a verified private encrypted database on the same volume. Persist a recoverable attempt marker and key together, publish without replacement, then retire the marker. Define recovery for every partial state before normal file detection.
  2. Reconcile only proven owned artifacts. Preserve ambiguous legacy key-only and empty-file cases for explicit recovery. Never log secrets. Verify compatibility with old configuration and backup recovery.
  3. Share a core no-replace publication primitive with Move. Verify platform semantics and fail safely where exclusive publication is unsupported.
- Validation: Kill a child process before and after each durable transition, restart twice, and compare the selected path, ability to unlock, entry markers and backup access. Replay exit 81, duplicate create, competing file arrival, stale selection and cleanup failure. No zero-byte live database, silent key removal or automatic deletion of unknown files. Race a final-path collision and verify the competing file survives byte for byte.
- Notes: Creation. Review B · src-tauri/src/commands/auth/auth_core.rs:321–357, 437–456, 603–636. Run all P0 proofs together before P1.

### Task 4: P1 · Bind reset to the confirmed journal

- Status: COMPLETED
- Depends On: 1, 2, 3
- Objective: Only the confirmed unlocked registration and session can be reset. A stale operation cannot delete a replacement.
- Steps:
  1. Capture identity before confirmation in PreferencesDataTab. Pass it through the typed IPC wrapper, validate before snapshot and keep job admission closed through deletion. Recheck registration, session transition and file identity under serialized operations without recursively locking.
  2. Reject stale and already-locked requests. Emit the correct terminal event after the attempt even on failure. Preserve documented snapshot-failure policy and retained keys. Correct the missing-file instructions in website/docs-src/07-preferences.md:223.
  3. Release backup_ops before awaiting lock-time file release. Reacquire and revalidate before deletion, following auth_directory.rs:153–177. Expose a shared transition check for Move.
- Validation: Insert barriers before snapshot and after close. Switch A to B, reopen A or replace the same path. Verify neither file disappears on stale intent, or the switch waits until only A is deleted. Test the ordinary reset, failed deletion, failed snapshot and both missing-file screens after restart. Force a lock-time snapshot to contend for backup_ops and verify completion within a bounded timeout.
- Notes: Reset. Review C · auth_core.rs:556–591 and website/docs-src/09-backups.md:46–47. Requiring a snapshot for all resets is a separate policy change.

### Task 5: P1 · Publish a recoverable journal move

- Status: COMPLETED
- Depends On: 1, 2, 3, 4
- Objective: A failed or interrupted move leaves a discoverable, openable journal with its backup history and preserves unrelated files.
- Steps:
  1. Check identity before the folder dialog and again at execution. Reuse the Reset identity check and Creation no-replace primitive. Distinguish missing, inaccessible and new sources. Stage exclusively, verify and sync the database and backup copies, then publish without clobbering late arrivals.
  2. Persist recoverable phases and switch registration durably before retiring originals. Reconcile on restart, retain ambiguous duplicates and respect external backup ownership. Exercise both move-backup choices.
- Validation: Replay D with a sentinel, read-only configuration, occupied destination, inaccessible source, failed backup copy and interruption at every boundary. Compare sentinel bytes, reopened entries, registration, backup inventory and a restored snapshot. Repeat no-replace checks on supported filesystems.
- Notes: Move. Review D · src-tauri/src/commands/auth/auth_directory.rs:40–146 and docs/todo/TODO.md:25 (TODO-0176).

### Task 6: P1 · Stop PDF publication on lock

- Status: COMPLETED
- Depends On: 1, 2, 3
- Objective: A cancelled or invalidated print operation removes its decrypted UI and cannot publish a PDF after lock. A successful export includes acknowledged edits.
- Steps:
  1. Pick the destination first, flush and recheck the initiating session. Register the whole render with backend job cancellation. Abort on teardown and remove the layer immediately. Check each awaited operation and page boundary.
  2. Validate session, file identity and protected destinations at the backend commit boundary. Serialize commit against lock, write off the event thread and use existing private export staging and cleanup. Keep direct attachment writes without extra plaintext copies.
  3. Keep a backend-owned job token bound to the initiating session and transition across both IPC calls and WebView rendering. A command-local RunningJob drops too soon (jobs.rs:35–49,94–100). Retire only the matching token on completion, failure, cancellation, lock, reload or renderer loss. Require backend invalidation even without frontend finally. Stage off the DB mutex. Define lock order and serialize final token validation and atomic publication against transition start. Recheck shared ensure_safe_destination at commit. Compare existing protected file identities by Windows volume and file ID or Unix device and inode for every writer including attachments.
- Validation: Repeat E with decode paused, then with commit paused. Lock and switch, release the pause and require no new PDF, unchanged old target, no hidden layer or temporary residue. Test failed flush, protected aliases, disk full and cancellation. Open a successful PDF and inspect recent text, images and pagination. Inject renderer loss, exception and reload between IPCs. Prove the next export starts, stale completion cannot retire its replacement, and concurrent lock and commit cannot deadlock. Create a hard link to synthetic config after selection and verify rejection by PDF and attachment writers.
- Notes: PDF. Review E · ExportOverlay.tsx:175–223, files.rs:22–34 and docs/todo/TODO_EXTRA.md:61–65,195–201. Keep full TODO-0195 scaling work separate.

### Task 7: P1 · Keep deferred edits on their original document

- Status: COMPLETED
- Depends On: 1, 2, 3
- Objective: A late image, Markdown or tag response cannot mutate a new or locked entry or show stale errors.
- Steps:
  1. Reuse the document generation from Undo. Capture session and target before reading, opening dialogs or starting tag operations. Check after awaits including errors and immediately before programmatic changes.
  2. Cover paste, drop, toolbar, Markdown and tag load/add/remove/create. Bind backend tag writes to the initiating editor session and enforce applicable lock rules. Preserve successful same-entry operations.
  3. Coordinate EditorSession validation in commands/tags.rs with src/lib/tauri/tags.ts, every caller and IPC contract tests.
- Validation: Repeat F with delayed FileReader and decode, navigate A to B and A to B to A, then lock during a read. Verify stored HTML and image references after restart. Delay tag and Markdown replies across matching IDs in two journals. Assert unchanged unrelated rows, tags and UI. Include a positive insertion control. Dispatch a delayed tag mutation after switching and require backend rejection even if the UI guard is bypassed.
- Notes: Delayed. Review F · DiaryEditor.tsx:69–130, EditorPanel.tsx:237–276 and EntryTags.tsx:64–116. Only the image variant was reproduced.

### Task 8: P1 · Cancel scans before OS lock waits

- Status: COMPLETED
- Depends On: 1, 2, 3
- Objective: An active or newly admitted search cannot consume the OS flush window by waiting on cancellation behind its own database guard.
- Steps:
  1. Cancel before first database acquisition and prevent new scans during transition. Preserve session targeting, fail-closed behavior, the absolute deadline and existing idle and focus-loss paths.
  2. Exercise the actual scan, the OS worker and the editor acknowledgement path. Keep deterministic synchronization independent of machine speed. Record timings separately from pass criteria.
  3. Close search admission before cancellation. Capture and recheck the transition generation before and under the database guard (jobs.rs:53–69 and search.rs:44–66). Keep admission closed through flush and session removal. Exempt the required flush save. Use scoped cleanup for early returns and panic.
- Validation: Hold a scan until cancellation with a bounded watchdog. Require cancellation before guard release. Repeat the empty and 1,500-row runs, confirm a responsive editor flushes and reopens with its pending edit. A silent editor must still lock and a newer session must survive. Run platform tests on Windows and macOS where available. Pause inside request_flush and dispatch a new search. Require prompt rejection, successful pending save and restored search after unlock. Exercise AlreadyLocked and error exits.
- Notes: Lock. Review G · src-tauri/src/commands/auth/mod.rs:477–509,647–650. Use a synthetic event without suspending the user’s machine.

### Task 9: Cleanup Intermediate Artifacts

- Status: COMPLETED
- Depends On: 4, 5, 6, 7, 8
- Objective: Permanent regression tests and updated documentation remain without probe code, private data or unrelated edits.
- Steps:
  1. Update user documentation, relevant diagrams, architecture notes and changelog alongside owning changes. Check TODO acceptance individually. Regenerate affected website outputs and diagrams and review incidental changes.
  2. Remove only owned synthetic fixtures, temporary instrumentation and debug hooks. Preserve redacted evidence and existing work. Inspect git status and diffs against the baseline inventory.
  3. Update docs/ARCHITECTURE.md:58–74 and docs/diagrams/save-entry.mmd to cover document ownership, save acknowledgement and failed transitions.
- Validation: Run git diff --check and inspect git status --short including untracked files. Confirm no secrets, real journal data, fault-injection environment switches or temporary PDF outputs ship. Verify source links and documentation against the tested behavior. Verify the regenerated diagram and documentation against the tested navigation and lock paths.
- Notes: Cleanup. Review architecture section and docs/best-practices/POST_TASK_BEST_PRACTICES.md §1.

### Task 10: Final Verification

- Status: COMPLETED
- Depends On: 9
- Objective: All confirmed defects are covered by permanent tests and pass integrated verification on the final tree.
- Steps:
  1. Run the project gates on the cleaned tree. Replay the combined two-journal workflow and each destructive scenario in independent fresh copies. Record build, platform, actual assertions, negative controls and unresolved platform coverage.
  2. Reopen any affected task after a failure or follow-up edit. Rerun dependent checks before closing. Report residual limitations and leave unrelated changes untouched.
- Validation: Execute the final check below. Require observed user outcomes, including successful controls, after full process restart. A missing required desktop run or a skipped negative test blocks completion. Build fresh with bun run test:e2e:local, run stateful twice on the same synthetic root, and verify coverage includes unstaged and newly added production lines.
- Notes: Verify. Record only synthetic identifiers and outcomes. No release or remote publication.

## Project Gates

- Use the repository domain guides. Verify shipped behavior in the sandbox via bun run agent:dev:start, bun run agent:dev:probe and bun run agent:dev:stop. Use --keep-sandbox for intentional restart only. Never connect to a foreign session.
- Update website/docs-src and run bun run website:build-static for visible changes. Regenerate changed diagram sources with bun run diagrams. Use todo-manager for any backlog changes. Close only fully satisfied items. Follow docs/best-practices/POST_TASK_BEST_PRACTICES.md.
- A subsequent explicit user instruction to implement this plan authorizes reversible local implementation and validation. Record that instruction in the companion approval section before the first ledger event. Never edit the frozen contract to record approval. No commit, push or release is authorized by the plan.

## Pre-flight Checks

Run these final gates in Task 10. At startup check Git status, revision, agent doctor and targeted baselines.

- [ ] `bun run format:check`
- [ ] `bun run check:ui-errors`
- [ ] `bun run type-check`
- [ ] `bun run lint`
- [ ] `bun run test:run`
- [ ] `bun run build`
- [ ] `bun run validate:locales`
- [ ] `bun run diagrams:check`
- [ ] `bun run test:scripts`
- [ ] `bun run check:test-runners`
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `bun run test:e2e:local` on Windows or Linux to build the current release binary and run the clean lane (e2e/CLAUDE.md:48–54).
- [ ] `bun run test:e2e:stateful` twice on the same fresh, isolated E2E_STATEFUL_ROOT. Verify the second run reopens existing journals (e2e/CLAUDE.md:66).
- [ ] `node scripts/check-diff-coverage.mjs --generate --working-tree` against the recorded base using --base. Include new source files via intent-to-add in the isolated checkout. Inspect the reported files and denominator. An empty diff cannot prove coverage of changed production lines (scripts/check-diff-coverage.mjs:432–442).
- [ ] `git diff --check`

## Decision Log

Neon 4 recommended revision before execution. The revised contract covers cross-command PDF cancellation, search admission during lock, shared publication, transition ordering and clean-session gates. Record implementation deviations before the next task.

## Final Verification

Run the companion pre-flight checks. Create local A and password B with matching entry IDs and snapshots. Edit, navigate, undo, delay paste, export during lock, search during lock, restart and inspect both journals and restored snapshots. Repeat reset and move faults on disposable clones. Compare exact bodies, IDs, registration, backup inventory, output files and ability to unlock. Require successful normal operations too. Recheck all results on the cleaned tree.

## Approval Gate

Approved by user on 2026-12-27. Local implementation, validation, and atomic local commits authorized; no push or release.

## Plan Self-Check

Run: 2026-12-27

~~~text
python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-12-27-fenmark-journal-integrity-and-privacy-plan.md --strict
0 error(s), 0 warning(s)
~~~

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
