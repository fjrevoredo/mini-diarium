# Agent-first development in Fenmark

13 December 2026 · Workflow proposal, based on the [architecture review](2026-12-13-architecture-review.md) and [local setup findings](./2026-12-13-local-agent-setup-plan.md)

An agent should be able to start from a clean checkout, reproduce a reported defect, implement a scoped change, demonstrate its effect and leave a reviewable handoff. Maintainers retain decisions about product behavior, data-loss tradeoffs, release approval and publication. The most useful first test of this goal is whether a second agent can independently reproduce the same failure without the first conversation.

## Where the development loop loses time

The first architectural pass missed an [existing save design](../explorations/2026-10-12-save-model-redesign.md). Reading the code identified a stale-result risk, while running the desktop app proved visible cross-journal results. A clean reviewer identified a competing-lock scenario that a second desktop run reproduced. These three observations suggest prioritizing discoverability, deterministic reproduction and independent review ahead of adding more parallel agents.

| Priority | Improvement | How an agent would use it | Proof it helps |
| --- | --- | --- | --- |
| P0 | A small capability index | Look up a feature by current or legacy name and find its user docs, design decisions, commands, state owner, invariants, tests and open work. Begin with save, lock, search, restore and images. | A cold review finds the October design and all three lock paths before proposing changes. Check links and symbol references in CI. |
| P0 | Executable regression scenarios | Select a synthetic fixture, control event order, then assert visible UI, backend state and durable state after reopen independently. | A reviewer reproduces stale search, Timeline overwrite and native-close loss on the baseline, then observes the inverse on the fix. |
| P0 | Consistent verification entry point | Resolve changed paths to affected checks using the [post-task checklist](../best-practices/POST_TASK_BEST_PRACTICES.md) and [CI workflow](../../.github/workflows/ci.yml). Print intended commands before running. | A mixed TypeScript and Rust change selects both suites. Missing tools, zero discovered tests and skipped gates cannot report success. |
| P0 | Privacy-safe evidence | Save revision, fixture ID, operations, timings, assertion outcomes, exit status and tool versions in ignored per-run output. | A test with a planted synthetic marker fails if the marker, credentials, request bodies or journal paths appear in the evidence bundle. |
| P1 | Contract drift checks | Compare Rust command registration, typed wrappers, argument casing, error handling and session requirements. Include feature-gated commands explicitly. | A deliberately mismatched command or missing session parameter fails a test before desktop launch. |
| P1 | Component tests with production timing | Keep isolated tests, then add a second layer with actual debounce, deferred promises, fake clocks and disposal. | The [current search mock](../../src/components/search/SearchBar.test.tsx#L41) cannot hide a missing timer cancellation. |
| P1 | Reusable native lifecycle harness | Drive real minimize, close, reopen and targeted sandbox lock notifications. Gate access on verified ownership. | Confirm no user session is locked and no foreign application is closed. Test that a backend lock never leaves editor text visible. |
| P1 | Comparable performance evidence | Extend the [benchmark conventions](../../benchmarks/CLAUDE.md) with search retention, save latency, lock wait and image cleanup. Separate debug UI observations from release measurements. | Compare the same seed, profile, machine and repetitions across revisions. Report median, p95, peak memory and correctness together. |
| P1 | Independent review at the right boundary | Give a clean reviewer the pinned worktree, contract, diff and observable acceptance cases. Ask for competing event sequences and contrary evidence. | Each material objection has a disposition, source or test, and an owner. Recheck consequential revisions. |
| P2 | Portable handoffs | Use the [manual-planning skill](../../.agents/skills/manual-planning/SKILL.md) for multi-session work. Keep task status, blockers and next runnable IDs in one place. | A replacement agent can resume without rereading chat or rerunning an expensive check whose inputs are verified unchanged. |

## Matching a change to evidence

| Change | Fast feedback | Completion evidence |
| --- | --- | --- |
| Solid state, editor or search | Targeted Vitest and type-check | Frontend gates plus a real desktop reproduction for timing or lifecycle changes |
| Core database or crypto | Affected crate tests with synthetic data | Workspace tests, formatting, clippy and transaction or compatibility cases |
| IPC, auth or window lifecycle | Command-level tests and frontend failure injection | Both suites and a desktop check that independently reads UI, Rust and disk state after reopen |
| Development tooling | Script tests and runner discovery | Clean worktree startup, broken setup diagnostics, two concurrent instances and verified teardown |
| Markdown only | Check links, anchors, examples and claims | Proofread against the pinned revision and confirm the intended file list |

Reuse the existing [quality gate](../../scripts/pre-commit.js), [test runner check](../../package.json#L55) and [script test runner](../../scripts/run-script-tests.mjs). Combine the checks for all applicable scopes. Use flow and platform triggers as well as file paths. The [local E2E rule](../best-practices/POST_TASK_BEST_PRACTICES.md#L31) requires `cmd.exe /c bun run test:e2e:local` for full-stack changes, dependency updates, cross-layer flows including auth, entry save/load, search and import/export, window or viewport changes, and Windows or macOS conditional code. New or moved test files also require `test:scripts` and `check:test-runners`. A focused sandbox reproduction supplements the required suites.

Report each check as passed, failed, skipped with reason, or blocked. Include its command, exit code and test counts where applicable. [Missing coverage tooling](../../scripts/pre-commit.js#L218) and [missing coverage files](../../scripts/pre-commit.js#L288) can produce warnings despite a successful overall exit. Do not mark missing evidence as verified. A fast local selection must disclose omitted checks. Preserve the full CI requirements. The staged formatting hook and the manual quality gate have different responsibilities.

## A practical handoff record

Use a short machine-readable result plus a human summary. The following example illustrates the fields and contains no journal content.

```json
{
  "revision": "3ca2e0fc",
  "scenario": "search.reset-after-switch",
  "fixture": "two-local-journals",
  "platform": "windows",
  "profile": "dev",
  "intervention": "hold-response",
  "expectedSignalHitCount": 0,
  "signalHitCount": 200,
  "foreignTextVisible": true,
  "overlayOpen": true,
  "responseDelivered": true,
  "result": "reproduced"
}
```

The 200 hits were counted in shared state. The UI check established that foreign text appeared, without counting rendered rows. For the regression, confirm B returned a matching response, hold it, switch to A, verify the empty overlay is open, then release the response and observe delivery. After processing, require zero stale hits, no foreign text and no selectable foreign result. If the driver never intercepted or released the response, the test is inconclusive.

Record whether an injection delayed dispatch, delayed delivery or substituted an error. Reproduced means the baseline exhibited a defect. It must never be treated as a passing fix. Reuse evidence only when the complete inputs match. Record the full commit and clean-tree status, or a content fingerprint that includes staged, unstaged and relevant untracked sources. Include generated inputs, lockfiles, fixture seed and version, runner and tool versions, platform, build profile and options. Never fingerprint journal files or secrets. If an input cannot be verified, rerun the affected check. Keep screenshots synthetic and opt-in. Avoid persisting private data even inside ignored files.

### Evidence privacy

Allow only predefined fields such as revision and input fingerprints, approved fixture and scenario identifiers, event order, typed outcomes, counts, durations and sanitized tool versions. Use a command ID and known safe options in exported results. Reject free-form arguments, exception text, URLs, absolute paths and raw output. The launcher at the time of this review printed paths and could include a log tail on failure. Keep diagnostics local and outside the export pipeline. Test success, startup timeout, failed assertion and crash with synthetic markers in paths and error output. Reject artifacts containing those markers or unexpected fields before sharing.

## Measures of progress

Collect these locally from explicit development runs. No telemetry belongs in Fenmark.

- **Time to first trustworthy result.** Measure checkout to a passing targeted test and checkout to a verified sandbox separately, split by clean and warm builds.
- **Reliability.** Track startup false negatives, unrelated-target attachments, reruns, abandoned processes and incomplete cleanup. A wrong-target attachment or real-journal access is a stop condition.
- **Coverage of behavior.** Count high-impact defects with a repeatable failing baseline and passing fix, including negative controls and restart checks.
- **Review effectiveness.** Track material issues found by clean review, how many were reproduced and how many subsequently escaped the tests.
- **Handoff quality.** Measure how often a new session can resume from repository evidence alone. Record missing context rather than copying entire conversations.

A useful first demonstration is a clean worktree that runs one command to diagnose prerequisites, launches an isolated journal pair, reproduces the delayed-search case and exits with a redacted result and no leftover processes. That combined command is a proposal. The current commands are documented in the [Tauri development skill](../../.agents/skills/tauri-agent-dev/SKILL.md).
