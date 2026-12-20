# Fenmark architecture review, final findings

> Historical review of the December 13 baseline. See [PR #421](https://github.com/fjrevoredo/mini-diarium/pull/421) for the shipped changes and [TODO-0170](../todo/TODO_ARCHIVE.md) for the later OS session-lock save fix.

13 December 2026 · Local master `3ca2e0fc` · Desktop and source review with isolated synthetic data

**Start with save outcomes and session ownership.** A failed write can look successful to navigation, and a lock can end a session while work is pending. Fix search invalidation in parallel. Windows tests reproduced both stale writes and visible stale results across journals. For large journals, the strongest performance opportunity is to bound the amount of decrypted text retained by search.

| Priority | Finding | Evidence and confidence |
| --- | --- | --- |
| P0 | A failed save can let navigation proceed | Injected failure lost the edit on navigation. Native close also lost a recent edit. |
| P0 | Deferred writes lack a journal identity | A delayed Timeline write from A overwrote a matching row in B. |
| P0 | Clearing search leaves old work active | A delayed response populated 200 hits in shared state and showed text from B in A. |
| P0 | Competing locks can reopen the editor UI | Rust reported locked while the prior title remained visible. |
| P1 | Search materializes the journal before returning at most 200 hits | Debug latency measured below. Peak memory unmeasured. |
| P1 | Browsing can rewrite unchanged entries | Two unchanged flushes reproduced duplicate calls. |
| P2 | Image cleanup considers the entire journal on each content update | Confirmed query scope. Isolated SQL timings below. Full save cost remains unknown. |

Priorities reflect the potential consequence and strength of the evidence. They are engineering recommendations, not incident reports.

## Corrections to the initial assessment

- The [October save-model exploration](../explorations/2026-10-12-save-model-redesign.md) already documents failed saves, session ownership, unattended locks and redundant writes. Its v5 design is the starting point for the editor work. This report does not propose a second queue or a change to the current 500 ms debounce.
- The frontend search reset defect and backend session ownership require different fixes. A UI request counter cannot protect a database mutation.
- Throwing from every cleanup callback would introduce a lock regression. Removing every post-save date refresh would also remove a Timeline refresh signal.
- Streaming reduces retained data. It does not by itself release the database mutex, eliminate the scan or guarantee constant total memory. Image cleanup already has a reverse index, so its priority is lower pending measurement.

## 1. Give callers a reliable save outcome

[Editor persistence](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryPersistence.ts#L180) logs failures in the teardown writer. The [ordinary save path](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryPersistence.ts#L246) catches both the write and the subsequent date query together. A failed write can resolve normally, and a successful write followed by a failed refresh can be reported as a save failure.

[Date navigation](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryLifecycle.ts#L214) awaits the flush and then loads the destination. The [leave guard](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryLifecycle.ts#L440) protects intentional clearing of stored content. It does not certify that a nonblank edit reached disk. [Journal switching](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/journals.ts#L15) also proceeds after cleanup resolves.

**Recommendation.** Use the existing v5 proposal for one serialized writer per session. A receipt should identify the entry, revision and session that actually committed. Keep failed edits dirty, display a sanitized error, and retry transient failures only while that session is active. Treat a calendar refresh failure separately. A newer edit must remain dirty when an older receipt arrives.

| Transition | Required behavior |
| --- | --- |
| Date, entry, view or journal change | Keep the editor and its content available if the required write fails. Recheck edits made while awaiting the destination. |
| Explicit user lock | Distinguish it from unattended locks and make the failed-save outcome visible before discarding work. |
| Idle or focus-loss lock | Attempt a bounded flush and still reach the lock command on failure. Clear session state and surface a nonsensitive warning. |
| OS lock or suspend | Treat the last confirmed commit as the durability boundary. Do not retain unlocked content waiting for the UI. |

**Why the distinction matters.** [Idle and focus loss](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/App.tsx#L53) use [lockJournal](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/auth.ts#L248), which currently awaits cleanup before calling Rust and returns to unlocked on an error. In contrast, [the OS handler](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/auth/mod.rs#L155) emits a notification and immediately starts locking. The [frontend listener](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/auth.ts#L272) cannot acknowledge completion through that event. A pending edit may miss the last write. A longer debounce would enlarge that exposure.

**Verify.** Reject a write during navigation, then separately reject only the date refresh. The first must preserve the draft and block the switch. The second must leave the revision durable without rewriting it. Inject cleanup rejection and a stalled write on each unattended lock path. Verify locking, cancellation of future retries and absence of plaintext recovery files.

## 2. Bind deferred mutations to the originating database session

[Disposal](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryLifecycle.ts#L515) captures a snapshot, unregisters callbacks and starts asynchronous work without awaiting it. [Saving by ID](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/entries.rs#L47) checks that a connection is unlocked when the command executes. It cannot tell which connection produced the snapshot. Entry IDs are local to a database.

The reproduced failure required a delayed operation from A to reach Rust after B opens with a matching ID. Normal switching awaits registered callbacks, which reduces the opportunity. The live run forced that ordering by holding one actual save before dispatch. A lock followed by reopening the same path also creates a new session.

**Recommendation.** Capture an opaque session identity when the entry is loaded or created. Carry it through queued saves, creates, deletes and lock changes. Validate it under the same mutex as the mutation, following [with_same_session](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/auth/mod.rs#L186) and the [attachment command precedent](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/attachments.rs#L169). Reading the current identity at dispatch time would incorrectly bless old work. Invalidate frontend work on lock, switch and [restore](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/session.ts#L41).

**Verify.** Use two synthetic databases with the same entry ID. Pause a teardown write, switch databases, then release it. Assert rejection and unchanged content in B. Repeat after reopening A and after restoring a snapshot at the original path. Include pending creation and blank-entry deletion.

## 3. Cancel search on input changes and session reset

[SearchBar](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/search/SearchBar.tsx#L29) increments its sequence when a search starts. The [debounce helper](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/lib/debounce.ts#L15) exposes cancellation, but the short-query branch and component cleanup do not call it. [Reset](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/search.ts#L34) clears shared signals without invalidating existing callbacks.

Two independent sequences explain the defect.

1. Type a valid query, then clear it within 500 ms. The timer can still start the old query.
2. Start a query, then clear it or enter another valid query. Until another search actually starts, the previous response can still pass the sequence check.

[SearchResults](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/search/SearchResults.tsx#L72) renders a nonempty result list even when the current query is too short. The existing [stale-response tests](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/search/SearchBar.test.tsx#L41) bypass the timer, so they do not exercise that window.

**Recommendation.** Invalidate prior work synchronously on every input change, close, disposal and session reset. Cancel pending timers. Guard success, failure and loading-state updates with both request and session identity. Keep resets effective even if the overlay remains mounted.

**Verify.** Use fake timers with the real debounce and deferred IPC promises. Clear before dispatch and assert zero calls. Clear after dispatch and assert no results return. Close and reopen, reject an old request during a newer one, and reset while switching journals. Check the visible list, total count and loading flag.

## 4. Stream search while preserving the result contract

[The database reader](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/read.rs#L160) collects encrypted rows, then consumes them into decrypted entries. [Row conversion](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/read.rs#L22) also decrypts and parses optional metadata. [Search](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/search/mod.rs#L50) retains all entries, builds every matching snippet, sorts and truncates. The two full vectors need not simultaneously contain every payload. The earlier rough data-size example was not a peak-memory measurement.

**Recommendation.** Add a search-specific row visitor inside core. Preserve the existing IPC shape and avoid a persistent plaintext index. Read newest dates first with ascending IDs within a date. The current reader orders by date and ID ascending, then a stable reverse-date sort preserves same-day ID order. Keep the first 200 hits and count all remaining matches without constructing additional snippets.

| Concern | Current | Proposed |
| --- | --- | --- |
| Retained Rust entry data | Whole journal | Current row or bounded batch, plus retained results and text buffers |
| Snippets | One per match | At most 200 |
| Exact total | Full scan | Full scan |
| Ordering | Sort all matches in Rust | Ordered SQL cursor, subject to query-plan verification |

**Tradeoffs.** Skipping metadata changes what happens when an entry has unreadable metadata. Decide whether search should still fail in that case and add a fixture. Inspect the SQL plan for mixed date and ID directions before adding an index. [The command](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/search.rs#L22) holds [the shared database guard](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/commands/auth/mod.rs#L174) for the entire scan. Moving work onto a worker alone leaves writes and locking waiting. Measure contention separately. Cooperative cancellation must be observable without acquiring the same occupied mutex.

**Verify.** Compare old and new results on identical synthetic journals, including Unicode, HTML, duplicate dates spanning the 200th hit, no matches and all matches. Record peak memory, median and p95 search latency, plus time for a concurrent save or lock to acquire the guard. Use the same release build settings, machine and corpus. Never log real queries or entry contents.

## 5. Skip clean writes without breaking Timeline updates

[Snapshot capture](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryPersistence.ts#L149) checks hydration, not whether the user edited the entry. [The update transaction](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/update.rs#L23) replaces links, counts words, reads the old row, assigns a new modification time and encrypts the replacement. The October exploration recorded unchanged browsing changing timestamps in a live app. The live run reproduced this with the current build.

**Recommendation.** Use the same durable revision as finding 1. Skip only a clean entry with no outstanding work. Preserve hydration checks, title, formatting, metadata, pending creation and intentional-clear behavior. Do not reset dirty state when a newly created entry receives its ID.

[The dates query](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/read.rs#L138) returns every distinct date. [Timeline](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/timeline/Timeline.tsx#L25) uses that array as an invalidation signal for previews and titles too. Give content changes a dedicated revision before avoiding redundant date queries. Update calendar membership on first creation and last deletion for a date, and refresh after bulk changes. Removing the old-row read also changes corruption detection. Preserve that behavior or explicitly decide how an unreadable stored row should be handled.

**Verify.** Browse previously saved entries without editing and assert zero updates and identical timestamps. Edit only formatting, then only metadata. Confirm updated Timeline previews after navigation, correct calendar markers for same-day siblings, and no lost edit when typing during a save.

## 6. Limit image collection to removed references

[Image storage](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/images/storage.rs#L142) replaces an entry’s links, then [cleanup](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/images/storage.rs#L256) considers all images against all distinct linked IDs. The [schema](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/schema/create.rs#L241) already indexes image IDs in the link table. A global query is confirmed. Its actual cost requires profiling.

**Recommendation.** Within the existing transaction, compare previous and replacement IDs. Check only removed candidates for remaining references after relinking. Preserve shared images and rollback semantics. Keep a separate full sweep for historical orphans. Review [insertion](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/insert.rs#L56) and [deletion](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/entries/delete.rs#L38) before changing the shared helper.

**Verify.** Compare text-only saves across increasing image counts, with clean-write skipping disabled for that measurement. Test unchanged links, shared blobs, final unlink, injected rollback and historical orphans. Defer the optimization if this work is insignificant after eliminating clean saves.

## Final verification evidence

Five temporary characterization tests passed in Vitest 5.1.1 at the pinned revision. These assertions deliberately describe **undesirable current behavior**. For permanent regressions reverse the expectations as described above. No production code was changed. The temporary files were removed after running them.

| Probe | Observation |
| --- | --- |
| Hydrate entry 1 in the [persistence fixture](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/layout/editor-panel/useEntryPersistence.test.ts#L65), reject the next save, await flush | Promise fulfilled with undefined, one save attempt, zero calendar reads. |
| Flush the same nonblank fixture twice without editing | Two save calls and two date reads. This measures IPC attempts, not commits. |
| Render SearchBar, set alpha, immediately clear, wait past 500 ms | One unwanted search dispatched. |
| Reset shared state after dispatch, then resolve one hit | One stale result returned to shared state. |
| Unmount after dispatch, reset, then resolve one hit | One stale result returned even after disposal. |

To repeat, use the [deferred IPC fixture](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/components/search/SearchBar.test.tsx#L15) without its debounce mock. Run each sequence in isolation, reset state before resolving the deferred response and inspect the signals after draining microtasks. Both fake timers advanced by 500 ms and real waits of 620 ms reproduced the behavior. These probes establish state mutation. The desktop run also established visible disclosure.

### SQLite experiment

Python SQLite 3.47.1, in memory, one linked image per entry, integer primary keys and the link indexes from the schema. Each query deleted zero rows. Values are median microseconds over 30 executions after two warmups per size. The candidate query checks one still-shared image. It excludes the cost of computing the changed IDs.

| Linked images | Current global cleanup (µs) | One indexed candidate (µs) |
| ---: | ---: | ---: |
| 100 | 14.35 | 0.8 |
| 10,000 | 1,880 | 0.9 |
| 50,000 | 9,613.2 | 0.9 |

Reproduce with IDs 0 through N−1, linking each ID to the same entry number. Compare the [current DELETE](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/crates/mini-diarium-core/src/db/queries/images/storage.rs#L259) with the candidate below. Time execution through completion with a monotonic clock.

```sql
DELETE FROM images WHERE id = 1
AND NOT EXISTS (SELECT 1 FROM entry_images WHERE image_id = 1);
```

EXPLAIN QUERY PLAN showed scans of images and the covering link index for the global query. The candidate used two indexed lookups. Separately, selecting ID and date with ORDER BY date DESC, id ASC used the date index and a temporary B-tree for the last term. Measure the actual projection with the bundled SQLite before changing indexes. These results do not predict end-to-end speedup.

## Windows desktop evidence

**Build and method.** Ran the pinned Windows debug app via Tauri dev and WebView2 in the isolated agent sandbox. Two synthetic local-only journals used different files and overlapping IDs. Drove actual controls, frontend state actions and Rust commands via the app WebView. Where indicated, a temporary WebView fetch wrapper held an outgoing IPC call, delayed a real response or returned an explicit error. These are controlled schedules, not estimates of natural frequency. The sandbox was removed after testing.

### P0 findings and controls

| Scenario | Intervention and observed result |
| --- | --- |
| Ordinary save and browse | An edit persisted normally. Previous-day navigation without an edit emitted save_entry and get_all_entry_dates and changed date_updated. |
| Navigation on failure | Reject save_entry at autosave and again on navigation. The date changed. Returning showed the original title both in the UI and Rust. Rejecting only the calendar read instead left the new title committed despite the save error log. |
| Explicit lock | Reject the pending save and lock. Rust locked. Unlock showed the previous title. Preserve user choice on elective transitions while retaining unattended lock priority. |
| Native close | A held autosave was lost after closing and reopening. In a separate run without IPC injection, dispatch a title input and request native window close. The automation took 112 ms through the close request, inside the 500 ms debounce. After restart neither same-day row had the edit. The [exit hook](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/lib.rs#L92) snapshots the connection without a frontend durability acknowledgement. |
| Wrong-journal mutation | Hold the next outbound save, toggle Timeline in A and verify the editor unmounts. Switch with the app journal and auth state functions, create row 1 in B and save a distinct title. Release the real dispose request. Reading B through Rust returned A’s title. Repeating across lock and reopen of the same file also overwrote a newer title. |
| Whole restore | Create a manual snapshot, change row 1, hold an explicit save before dispatch and restore the snapshot. Verify the old title returned, then release the save. Rust accepted the late title against the replacement. This tests the command boundary. An absent backup rejected with the journal still unlocked. Selective restore added one same-day sibling. |
| Search clear | Type a valid prefix, then clear before 500 ms. The empty field displayed one hit. Delaying the response until after clearing also displayed the stale hit. |
| Wrong-journal search | Hold a completed search response from B. Lock, switch to A, unlock and reopen the search overlay. Release the old response. The query was empty, the result signal held 200 hits and B’s text was visible in A. |
| Lock controls | A five-second idle timer and native minimize beyond the focus debounce both locked Rust. The idle edit survived unlock. A simulated focus-loss event also locked. A Windows session-lock message sent only to the sandbox window reached the [native handler](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src-tauri/src/screen_lock.rs#L79). A held save missed the lock and the prior title remained after unlock. The workstation itself was never locked. |
| Competing lock requests | Hold the first save during frontend lock. After 950 ms the UI was locking and Rust still unlocked. Send the same Windows notification. Rust became locked while the UI was still locking. Release the save. The frontend lock rejected and the editor returned with the previous title visibly populated even though is_diary_unlocked remained false. A fresh auth refresh cleared it. |

**New lock finding.** [The event listener](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/auth.ts#L282) skips the locked transition while an animation owns it. [The catch path](https://github.com/fjrevoredo/mini-diarium/blob/3ca2e0fc7c5ec2f47175055daba7f96cc7277e10/src/state/auth.ts#L263) can subsequently restore unlocked state. Treat a confirmed lock as authoritative, invalidate older continuations and clear rendered content immediately. Require a new successful unlock before displaying it again. A frontend timeout cannot preempt a held Rust mutex.

**Blank-entry control.** The real delete-if-empty command refused a nonblank stored row. A direct save of blank HTML then succeeded, and cleanup deleted it. This establishes that the two commands enforce different rules. It does not show accidental deletion through normal typing. Preserve deliberate clearing and attachment semantics when moving the decision inside the transaction.

### Search and images

In B, 1,000 synthetic matching entries across 20 dates contained a common Latin term, Japanese text and approximately 2 KB each. Five Latin queries took 2,036, 1,871, 1,724, 1,738 and 1,795 ms from invocation to response, median **1,795 ms**. The Japanese query took 1,726 ms. Both returned 200 of 1,000 in date-descending, same-day ID-ascending order. A no-hit scan took 1,749 ms. In a separate run, a frontend lock requested at 54 ms completed at 2,091 ms, shortly after the search returned at 2,078 ms. The database was locked. This includes frontend cleanup and animation and does not isolate mutex wait.

Two entries sharing one synthetic PNG produced usage counts of two, then one after unlinking, then no image after deleting the last referencing row. Treat this as a preservation test. The SQL experiment isolates cleanup cost separately.

### Interpretation and implementation handoff

The desktop run confirms all six original concern areas and adds the competing-lock defect. The highest priorities are session isolation, immediate removal of locked content and durable transitions. Debug timings are not release benchmarks. The tests do not establish production frequency, platform parity or performance of unimplemented changes. Forced rollback failure, memory comparisons and before/after gates belong to the [implementation notes](2026-12-13-journal-persistence-and-search-notes.md). The [local agent setup plan](2026-12-13-local-agent-setup-plan.md) and [agent-first workflow](2026-12-13-agent-first-workflow.md) cover reproducibility.
