import { retryBusy, serialized, saveNotice, setSaveNotice } from './saveQueue';
import { captureEditorSession, editorSession, drainEditor } from '../../../state/editorSession';
import { flush, createSignal, untrack, type Accessor, type Setter } from 'solid-js';
import type { Editor } from '@tiptap/core';
import { createEntry, deleteEntry, entryHasContent } from '../../../lib/tauri';
import type { DiaryEntry, EntryMetadata } from '../../../lib/tauri';
import {
  registerCleanupCallback,
  registerEntriesAddedCallback,
  registerReloadCallback,
  registerNavigationGuard,
  refreshEntryMembership,
} from '../../../state/entries';
import { selectedEntryId, setSelectedEntryId } from '../../../state/ui';
import { confirmInApp } from '../../../state/confirm-dialog';
import { createLogger } from '../../../lib/logger';
import type { useI18n } from '../../../i18n';
import { computeIsEmpty, type EditorEmptyCheckHook } from './useEditorEmptyCheck';
import { fetchEntriesOrdered } from './useMultiEntryNav';
import { useEntryPersistence, isBlankEntry, type DebouncedSaveFn } from './useEntryPersistence';
import {
  clearEntryFromEditor,
  commitEntryToEditor,
  resolveEntryHtml,
  type EntryCommitTargets,
} from './entryHydration';

const log = createLogger('Editor');

export interface UseEntryLifecycleOptions {
  t: ReturnType<typeof useI18n>;
  selectedDate: Accessor<string>;
  editorInstance: Accessor<Editor | null>;
  title: Accessor<string>;
  setTitle: Setter<string>;
  content: Accessor<string>;
  setContent: Setter<string>;
  setWordCount: Setter<number>;
  dayEntries: Accessor<DiaryEntry[]>;
  setDayEntries: Setter<DiaryEntry[]>;
  currentIndex: Accessor<number>;
  setCurrentIndex: Setter<number>;
  pendingEntryId: Accessor<number | null>;
  setPendingEntryId: Setter<number | null>;
  isCreatingEntry: Accessor<boolean>;
  setIsCreatingEntry: Setter<boolean>;
  emptyCheck: EditorEmptyCheckHook;
  entryMetadata: Accessor<EntryMetadata | null>;
  setEntryMetadata: Setter<EntryMetadata | null>;
  bumpDocumentGeneration: () => void;
}

export interface EntryLifecycleHook {
  loadEntriesForDate: (date: string) => Promise<void>;
  startEntryCreation: (reason: string) => void;
  /**
   * Awaits and settles (save-or-delete) an in-flight createEntry() call without touching
   * pendingEntryId/dayEntries/currentIndex. No-op if no creation is in flight. Must be
   * called before any navigation-away path proceeds (dispose, date switch, entry switch,
   * lock) — otherwise the in-flight entry's typed content is lost. See TODO-0089.
   */
  flushPendingCreation: () => Promise<void>;
  /** See `EntryPersistenceHook.flushCurrent` — the only public write entry point. */
  flushCurrent: (path: string) => Promise<void>;
  /**
   * Discards whatever the editor is currently showing and re-fetches the selected date's
   * entries, **without saving**. For when the journal's content changed underneath the app
   * without a lock/unlock cycle (a whole-journal restore, Task 4.2) — flushing here would
   * write pre-restore content back over the restored entry. Registered as a reload callback
   * automatically; exposed for direct use and for tests.
   */
  discardAndReload: () => Promise<void>;
  /**
   * Wait for creation and durable edits before leaving the entry. If leaving
   * would erase stored content, ask for confirmation. Cancel restores the
   * original entry and keeps it open. Confirm deletes it and clears the editor.
   * The navigation guard also covers callers outside EditorPanel.
   */
  canLeaveCurrentEntry: (path: string) => Promise<boolean>;
  debouncedSave: DebouncedSaveFn;
  /** Setters that must be written together whenever the displayed entry changes. */
  entryCommitTargets: EntryCommitTargets;
  loadGeneration: () => number;
  /** Reactive: true while a loadEntriesForDate() is in flight. */
  isLoadInFlight: Accessor<boolean>;
  isDisposed: () => boolean;
  dispose: () => void;
}

/**
 * Orchestrates loading, creation, and teardown for the entry the editor is showing.
 *
 * The write path — snapshot capture, the `hydratedEntryId` guard, the debounce, and the
 * save-vs-delete decision — lives in `useEntryPersistence`, which this hook drives and
 * nothing else may reach.
 */
export function useEntryLifecycle(opts: UseEntryLifecycleOptions): EntryLifecycleHook {
  const session = captureEditorSession();
  let loadRequestId = 0;
  let pendingCreationPromise: Promise<DiaryEntry> | null = null;
  let creationInFlight = false;
  let creationDate = '';
  let failedCreationDate: string | null = null;
  /**
   * Coalesces concurrent `canLeaveCurrentEntry` callers into one check (TODO-0104
   * follow-up). Two call sites can legitimately race for the same click: a search-result
   * click on an entry already on the open day sets `selectedEntryId` before awaiting its
   * own guarded date/view change, and that write synchronously fires EditorPanel's
   * same-day deep-link effect, which calls `navigateToEntry` — invoking this function a
   * second time for the same "may I leave the current entry?" question before the first
   * call has resolved. Since both callers are asking about the exact same current-entry
   * snapshot, coalescing is correct, not just a race workaround: there is only ever one
   * real answer to ask for. Without this, `confirmInApp()`'s single-pending-call design
   * (see its own doc comment) means the second call's dialog silently overwrites the
   * first's `pendingResolve`, permanently orphaning the first caller's promise — which
   * left `navigateToEntry` hung mid-flight and the intended entry switch never happening.
   */
  let leaveCheckInFlight: Promise<boolean> | null = null;
  /**
   * A keystroke that arrived while a load was in flight. The creation it asked for is
   * re-evaluated once the load settles rather than acted on immediately. See TODO-0089.
   */
  let queuedCreationReason: string | null = null;
  /** Added entries are not shown yet, because a creation or a draft that is not stored is open. */
  let addedEntriesWaiting = false;

  // Starts true: the mount-time load effect always runs, and the auto-focus effect in
  // EditorPanel must not invite typing before the first entry has been hydrated.
  const [loadInFlight, setLoadInFlight] = createSignal(true);
  let loadingNow = true;

  /**
   * Reconciles the display after the persistence coordinator auto-deleted the blank entry
   * the editor was showing. The coordinator has already refreshed `dayEntries` and the
   * calendar dates; only "which entry shows now" is decided here, because that needs
   * `currentIndex` and the atomic commit helpers.
   */
  const onEmptyEntryDeleted = async (remaining: DiaryEntry[], isStale: () => boolean) => {
    if (remaining.length > 0) {
      // Other entries remain — navigate to the nearest so the editor always shows
      // real content after a blank entry is auto-deleted. Without this, switching
      // days and back leaves pendingEntryId=null with stale blank content,
      // permanently disabling the "+" button (Bug 2).
      const newIdx = Math.min(opts.currentIndex(), remaining.length - 1);
      const entry = remaining[newIdx];
      const html = await resolveEntryHtml(entry);
      if (isStale()) return;
      commitEntryToEditor(entryCommitTargets, entry, html, newIdx);
      // Prevent the debounced save that setContent triggers via TipTap —
      // the remaining entry is already persisted and has not changed.
      persistence.debouncedSave.cancel();
    } else {
      // No entries remain — reset so the next keystroke creates a fresh entry. Title and
      // content are deliberately left alone: the document the user is looking at is
      // already the blank one that was just deleted.
      flush(() => {
        opts.setPendingEntryId(null);
        opts.setCurrentIndex(0);
        opts.setWordCount(0);
        opts.setEntryMetadata(null);
      });
      entryCommitTargets.setHydratedEntryId(null);
    }
  };

  const persistence = useEntryPersistence({
    editorInstance: opts.editorInstance,
    title: opts.title,
    content: opts.content,
    pendingEntryId: opts.pendingEntryId,
    entryMetadata: opts.entryMetadata,
    dayEntries: opts.dayEntries,
    setDayEntries: opts.setDayEntries,
    onEmptyEntryDeleted,
  });

  const entryCommitTargets: EntryCommitTargets = {
    setCurrentIndex: opts.setCurrentIndex,
    setPendingEntryId: opts.setPendingEntryId,
    setTitle: opts.setTitle,
    setContent: opts.setContent,
    setWordCount: opts.setWordCount,
    setEntryMetadata: opts.setEntryMetadata,
    setHydratedEntryId: persistence.setHydratedEntryId,
    bumpDocumentGeneration: opts.bumpDocumentGeneration,
  };

  const captureDraft = () =>
    untrack(() => {
      const edInst = opts.editorInstance();
      const live = edInst && !edInst.isDestroyed ? edInst : null;
      const content = live ? live.getHTML() : opts.content();
      return {
        title: opts.title(),
        content,
        isEmpty: computeIsEmpty(live, content),
        metadata: opts.entryMetadata(),
      };
    });

  const draftIsBlank = (draft: { title: string; isEmpty: boolean }) =>
    draft.title.trim() === '' && draft.isEmpty;

  const clearFailedCreation = () => {
    failedCreationDate = null;
    if (editorSession() === session) setSaveNotice(null);
  };

  /**
   * Acts on a keystroke that was deferred because a load was in flight. If the load
   * supplied a real entry, its body has replaced whatever was typed into the pre-load
   * editor and there is nothing left to create.
   */
  const drainQueuedCreation = () => {
    const queued = queuedCreationReason;
    queuedCreationReason = null;
    if (queued === null || persistence.isDisposed()) return;
    if (untrack(opts.pendingEntryId) !== null) {
      log.info(`${queued}: deferred creation dropped — the load supplied an entry`);
      return;
    }
    const stillHasContent = untrack(() => {
      // The deferred keystroke may have been a title one — check both, or a title-only
      // intent (handleTitleInput on a blank day) is silently dropped.
      if (opts.title().trim() !== '') return true;
      const edInst = opts.editorInstance();
      const live = edInst && !edInst.isDestroyed ? edInst : null;
      return !computeIsEmpty(live, live ? live.getHTML() : opts.content());
    });
    if (!stillHasContent) return;
    startEntryCreation(`${queued} (deferred)`);
  };

  // Search deep links are consumed once. Entries are ordered oldest first.
  const takeStartingIndex = (entries: DiaryEntry[]): number => {
    const target = untrack(selectedEntryId);
    if (target !== null) setSelectedEntryId(null);
    const index = entries.findIndex((entry) => entry.id === target);
    return index >= 0 ? index : entries.length - 1;
  };

  const loadEntriesForDate = async (date: string) => {
    const requestId = ++loadRequestId;
    const superseded = () => persistence.isDisposed() || requestId !== loadRequestId;
    addedEntriesWaiting = false; // This load shows them.
    loadingNow = true;
    setLoadInFlight(true);

    try {
      // Flush an in-flight createEntry() first — if pendingEntryId is still null because
      // creation hasn't resolved yet, the flush below would no-op and the typed content
      // would be lost/misattributed to the new date. See TODO-0089.
      await flushPendingCreation();
      if (superseded()) return;

      // Flush any pending save for the current entry before switching dates.
      await persistence.flushCurrent('loadEntriesForDate');
      if (superseded()) return;

      const entries = await fetchEntriesOrdered(session, date);
      if (superseded()) return;

      opts.setDayEntries(entries);

      const startIndex = takeStartingIndex(entries);
      if (startIndex >= 0) {
        const entry = entries[startIndex];
        // Resolve everything the commit needs BEFORE touching a single signal — see
        // commitEntryToEditor's contract.
        const html = await resolveEntryHtml(entry);
        if (superseded()) return;
        commitEntryToEditor(entryCommitTargets, entry, html, startIndex);
      } else {
        clearEntryFromEditor(entryCommitTargets);
      }
    } catch {
      if (superseded() || saveNotice() === 'failed') return;
      log.warn('Failed to load entries');
      // Leave a coherent state. Nothing was committed, so the editor may still be showing
      // the previous entry — drop the hydration marker so the next flush is refused rather
      // than writing that document onto whatever pendingEntryId happens to hold.
      persistence.setHydratedEntryId(null);
    } finally {
      if (requestId === loadRequestId) {
        loadingNow = false;
        setLoadInFlight(false);
        drainQueuedCreation();
      }
    }
  };

  /**
   * Discards the editor's current entry state and re-fetches the selected date fresh —
   * never saves. `clearEntryFromEditor` nulls `pendingEntryId` first, which is what makes
   * `loadEntriesForDate`'s own `persistence.flushCurrent` call a guaranteed no-op rather
   * than a write of pre-restore content: `captureCurrentSnapshot` returns null the instant
   * there is no pending id to snapshot (see `useEntryPersistence`'s hydration-identity
   * guard). Cancelling the debounce first covers the case where a save was already queued
   * from typing that happened moments before the restore.
   */
  const discardAndReload = async (): Promise<void> => {
    persistence.debouncedSave.cancel();
    clearFailedCreation();
    clearEntryFromEditor(entryCommitTargets);
    await loadEntriesForDate(untrack(opts.selectedDate));
  };

  /** Replaces the list of the day and keeps the index on the open entry. */
  const replaceDayEntries = (entries: DiaryEntry[], openEntryId: number) => {
    const index = entries.findIndex((entry) => entry.id === openEntryId);
    if (index < 0) return;
    flush(() => {
      opts.setDayEntries(entries);
      opts.setCurrentIndex(index);
    });
  };

  /**
   * Shows entries that an import added to the selected date. The open entry and text that is
   * not saved yet stay as they are; only an empty day without a draft opens an added entry.
   */
  const showAddedEntries = async (): Promise<void> => {
    // Commit staged signal writes, so that the reads below see them.
    flush();
    const date = untrack(opts.selectedDate);
    // A load that is in flight can have read the day before the entries were added.
    if (loadingNow) return loadEntriesForDate(date);
    const openEntryId = untrack(opts.pendingEntryId);
    if (openEntryId === null) {
      // A load here would replace the draft.
      if (creationInFlight || creationFlush || !draftIsBlank(captureDraft())) {
        addedEntriesWaiting = true;
        return;
      }
      return loadEntriesForDate(date);
    }
    const generation = loadRequestId;
    const before = untrack(opts.dayEntries);
    try {
      const entries = await fetchEntriesOrdered(session, date);
      if (persistence.isDisposed() || generation !== loadRequestId) return;
      flush();
      // The list or the open entry changed during the read, so the result can be old.
      if (untrack(opts.dayEntries) !== before || untrack(opts.pendingEntryId) !== openEntryId)
        return showAddedEntries();
      replaceDayEntries(entries, openEntryId);
    } catch {
      if (persistence.isDisposed() || generation !== loadRequestId) return;
      log.warn('Failed to refresh the entry list');
    }
  };

  /** Call after a creation settles or a failed draft is dropped. */
  const showWaitingEntries = () => {
    if (!addedEntriesWaiting || creationInFlight || creationFlush || persistence.isDisposed())
      return;
    addedEntriesWaiting = false;
    void showAddedEntries();
  };

  /**
   * Re-fetches the given entry's on-disk content and commits it into the editor, without
   * touching `selectedEntryId` — that signal is a shared one-shot deep-link consumed
   * synchronously by EditorPanel's same-day deep-link effect, so writing it here would
   * race that consumer and lose the target before loadEntriesForDate ever reads it back
   * (see docs/entry-persistence-cancel-restore-plan.md's "Multi-Entry Wrinkle" section).
   * Used by canLeaveCurrentEntry's cancel branch (TODO-0104 addendum) to restore real
   * content the user just erased, instead of leaving the editor showing the blank state
   * that triggered the confirm dialog.
   *
   * Shares `loadRequestId` with `loadEntriesForDate` (same staleness token, same
   * increment-then-compare pattern) so a concurrent unrelated load — e.g. a lock/unlock
   * or a whole-journal restore firing while these awaits are in flight — cannot have its
   * result stomped by this one committing late. If the two awaits below reject (a
   * transient IPC failure, or the DB going away mid-teardown), the rejection propagates
   * to checkCanLeaveCurrentEntry's own try/catch, which already denies navigation and
   * logs — the editor is simply left as it was, not worse off than before this function
   * existed.
   */
  const restoreEntryFromDisk = async (entryId: number): Promise<void> => {
    persistence.debouncedSave.cancel();
    const requestId = ++loadRequestId;
    const isStale = () => persistence.isDisposed() || requestId !== loadRequestId;
    const date = untrack(opts.selectedDate);
    const entries = await fetchEntriesOrdered(session, date);
    if (isStale()) return;
    opts.setDayEntries(entries);
    const idx = entries.findIndex((e) => e.id === entryId);
    if (idx < 0) {
      // Entry vanished between entryHasContent's check and now (shouldn't happen in
      // practice) — clear rather than commit a mismatched index.
      clearEntryFromEditor(entryCommitTargets);
      return;
    }
    const entry = entries[idx];
    const html = await resolveEntryHtml(entry);
    if (isStale()) return;
    commitEntryToEditor(entryCommitTargets, entry, html, idx);
  };

  const startEntryCreation = (reason: string) => {
    if (creationInFlight || untrack(opts.isCreatingEntry)) {
      log.debug(`${reason}: isCreatingEntry guard fired — skipping duplicate creation`);
      return;
    }
    if (loadingNow) {
      // The keystroke landed in an editor that loadEntriesForDate is about to overwrite.
      // Creating now would duplicate the day's entry or attach the content to the wrong
      // id, so queue the intent and re-evaluate once the load settles. See TODO-0089.
      queuedCreationReason = reason;
      log.info(`${reason}: load in flight — deferring entry creation`);
      return;
    }
    // Input handlers already checked the new value. The title signal can still
    // hold the previous empty value until Solid commits this keystroke.
    if (reason === 'retry' && failedCreationDate !== null && draftIsBlank(captureDraft())) {
      log.info(`${reason}: draft is empty — clearing failed creation without retry`);
      clearFailedCreation();
      showWaitingEntries();
      return;
    }
    const date = failedCreationDate ?? untrack(opts.selectedDate);
    log.info(`${reason}: pendingEntryId null — creating entry for date ${date}`);
    creationInFlight = true;
    opts.setIsCreatingEntry(true);
    creationDate = date;
    const creationPromise = serialized(session, async () => {
      const entry = await retryBusy(session, () => createEntry(session, date));
      if (editorSession() === session) void refreshEntryMembership();
      return entry;
    });
    pendingCreationPromise = creationPromise;
    void (async () => {
      try {
        const newEntry = await creationPromise;
        if (pendingCreationPromise !== creationPromise) {
          // Preempted: flushPendingCreation() already claimed this promise (a
          // navigation-away path ran first) and will save-or-delete it directly by id.
          log.info(
            `${reason}: createEntry completed but was preempted by a flush, id=${newEntry.id}`,
          );
          return;
        }
        pendingCreationPromise = null;
        clearFailedCreation();
        if (persistence.isDisposed()) {
          log.warn(
            `${reason}: component disposed during createEntry — id=${newEntry.id}, content will be saved by cleanup callback`,
          );
          return;
        }
        log.info(`${reason}: createEntry completed, id=${newEntry.id}`);
        // The document in the editor IS this entry's content — it is the keystroke that
        // triggered the creation — so id and hydration land together.
        flush(() => opts.setPendingEntryId(newEntry.id));
        persistence.setHydratedEntryId(newEntry.id);
        // Own the first dirty revision before the membership read can fail or be superseded.
        const snap = persistence.captureCurrentSnapshot();
        if (snap !== null) {
          persistence.debouncedSave(
            snap.entryId,
            snap.title,
            snap.content,
            snap.isEmpty,
            snap.metadata,
          );
        }
        const refreshed = await fetchEntriesOrdered(session, date);
        if (!persistence.isDisposed() && opts.pendingEntryId() === newEntry.id)
          replaceDayEntries(refreshed, newEntry.id);
      } catch {
        if (pendingCreationPromise === creationPromise) {
          pendingCreationPromise = null;
          failedCreationDate = date;
          if (!persistence.isDisposed()) setSaveNotice('failed');
        }
        log.warn('Entry creation or refresh failed');
      } finally {
        creationInFlight = false;
        opts.setIsCreatingEntry(false);
        showWaitingEntries();
      }
    })();
  };

  // Claim the in-flight creation and retain its ID for retry while still mounted.
  // Capture the draft before awaiting creation. Navigation can replace the editor
  // while the backend is still assigning the new entry its ID.
  let creationFlush: Promise<void> | null = null;
  const flushPendingCreation = (): Promise<void> => {
    if (creationFlush) return creationFlush;
    if (!pendingCreationPromise && !failedCreationDate) return Promise.resolve();
    creationFlush = claimCreation().finally(() => {
      creationFlush = null;
      showWaitingEntries();
    });
    return creationFlush;
  };

  const claimCreation = async (): Promise<void> => {
    const creationPromise = pendingCreationPromise;
    if (creationPromise === null) {
      if (!failedCreationDate) return;
      if (!draftIsBlank(captureDraft())) throw new Error('Entry creation failed');
      log.info('Cleared failed creation after empty draft on leave');
      clearFailedCreation();
      return;
    }
    // Claim immediately (before awaiting) so startEntryCreation's own continuation can
    // detect it was preempted via `pendingCreationPromise !== creationPromise`.
    pendingCreationPromise = null;
    // Capture NOW, synchronously. Reading these after the await is the defect this
    // rewrite removes: by then the component may be disposed, the editor destroyed, or
    // the signals repointed at a different entry.
    const captured = captureDraft();
    let newEntry: DiaryEntry;
    try {
      newEntry = await creationPromise;
    } catch (error) {
      failedCreationDate = creationDate;
      if (!persistence.isDisposed()) setSaveNotice('failed');
      throw new Error('Entry creation failed', { cause: error });
    }
    clearFailedCreation();
    let snapshot = { entryId: newEntry.id, ...captured };
    if (!persistence.isDisposed()) {
      flush(() => opts.setPendingEntryId(newEntry.id));
      persistence.setHydratedEntryId(newEntry.id);
      // A native close may have timed out and reopened input before the id arrived.
      // Only the still-mounted draft on the creation date can supersede the capture.
      if (untrack(opts.selectedDate) === creationDate) {
        snapshot = persistence.captureCurrentSnapshot() ?? snapshot;
      }
    }
    await persistence.writeSnapshot(snapshot, 'flushPendingCreation', true);
  };

  /**
   * Asks "may I leave the current entry?" — see the `EntryLifecycleHook.canLeaveCurrentEntry`
   * doc comment for the contract. TODO-0104.
   *
   * Coalesces with any concurrent caller via `leaveCheckInFlight` — see that field's doc
   * comment for why two independent call sites can legitimately race for one user action.
   */
  const canLeaveCurrentEntry = (path: string): Promise<boolean> => {
    if (leaveCheckInFlight) return leaveCheckInFlight;
    const run = async (): Promise<boolean> => {
      try {
        return await drainEditor(async () => {
          await flushPendingCreation();
          if (!current()) return false;
          const allowed = await checkCanLeaveCurrentEntry(path);
          return allowed && current();
        });
      } catch {
        return false;
      } finally {
        leaveCheckInFlight = null;
      }
    };
    leaveCheckInFlight = run();
    return leaveCheckInFlight;
  };

  const current = () => !persistence.isDisposed() && editorSession() === session;

  const flushDraft = async (path: string) => {
    await persistence.flushCurrent(path);
    if (!current() || persistence.dirty()) throw new Error('Save not confirmed');
  };

  // A concurrent cleanup may already have removed a blank placeholder. Other errors must
  // block the transition because we cannot tell whether there is content to protect.
  const storedContent = async (id: number) => {
    try {
      return (await entryHasContent(session, id)) ? 'present' : 'blank';
    } catch (error) {
      if (/entry not found/i.test(String(error))) return 'gone';
      throw error;
    }
  };

  const checkCanLeaveCurrentEntry = async (path: string): Promise<boolean> => {
    try {
      const snap = persistence.captureCurrentSnapshot();
      if (snap === null) return true;
      if (!persistence.dirty() && opts.dayEntries().some((e) => e.id === snap.entryId && e.locked))
        return true;

      // Same save-vs-delete decision saveCurrentById uses — an ordinary save needs no consent.
      // Awaited: when the attachment list is not loaded for this entry, the backend decides.
      // Without that, a cleared entry whose files were not listed yet would reach the
      // hard-delete consent below, and "Delete entry" would silently take its files too.
      const shouldDelete = await isBlankEntry(snap.entryId, snap.title, snap.isEmpty);
      if (!shouldDelete) {
        if (persistence.dirty()) await flushDraft(path);
        return true;
      }

      const stored = await storedContent(snap.entryId);
      if (stored === 'gone') return true;
      if (!current()) return false;
      if (stored === 'blank') {
        await flushDraft(path);
        return true;
      }

      const confirmed = await confirmInApp(opts.t('editor.deleteConfirmMessage'), {
        title: opts.t('editor.deleteConfirmTitle'),
      });
      if (!current()) return false;
      if (!confirmed) {
        await restoreEntryFromDisk(snap.entryId);
        log.info(
          `${path}: canLeaveCurrentEntry cancelled — restored entry ${snap.entryId} from disk`,
        );
        return false;
      }

      persistence.debouncedSave.cancel();
      await serialized(session, () => deleteEntry(session, snap.entryId));
      if (!current()) return false;
      clearEntryFromEditor(entryCommitTargets);
      void refreshEntryMembership();
      log.info(`${path}: canLeaveCurrentEntry confirmed delete of entry ${snap.entryId}`);
      return true;
    } catch {
      log.warn(`${path}: editor navigation cancelled`);
      return false;
    }
  };

  // Register journal-lock cleanup. Fires when the journal is being locked: we flush any
  // in-flight creation + save so typed content is not lost when the DB closes.

  const unregister = registerCleanupCallback(async () => {
    await flushPendingCreation();
    await flushDraft('lockCleanup');
  });

  // Register the discard-and-reload callback (Task 4.2). Unlike the cleanup callback above,
  // this one must never flush — see discardAndReload's doc comment.
  const unregisterReload = registerReloadCallback(discardAndReload);

  const unregisterEntriesAdded = registerEntriesAddedCallback(showAddedEntries);

  // Register the navigation guard so Phase 2 call sites (outside EditorPanel) go through
  // canLeaveCurrentEntry too, via requestNavigationConsent(). TODO-0104.
  const unregisterNavigationGuard = registerNavigationGuard(() =>
    canLeaveCurrentEntry('navigationGuard'),
  );

  const dispose = () => {
    // Capture BEFORE flipping isDisposed and before cancelling the debounce. Teardown
    // ordering between DiaryEditor's onCleanup (editor.destroy()) and this call is not
    // stable across builds — dev tears the child down first, release last (see
    // src/CLAUDE.md gotcha #11) — so read the editor while it may still be alive and let
    // computeIsEmpty fall back to content() when it is not.
    const snapshot = persistence.captureCurrentSnapshot();
    persistence.markDisposed();
    loadRequestId += 1;
    persistence.debouncedSave.cancel();
    unregister();
    unregisterReload();
    unregisterEntriesAdded();
    unregisterNavigationGuard();
    // Elective transitions already drained the queue. Only a same-session unexpected
    // unmount can still need a final submission to the session's revision queue.
    if (session !== editorSession()) return;
    void (async () => {
      await flushPendingCreation();
      if (snapshot !== null) await persistence.writeSnapshot(snapshot, 'dispose');
    })().catch(() => log.warn('Entry teardown save failed'));
  };

  return {
    loadEntriesForDate,
    startEntryCreation,
    flushPendingCreation,
    flushCurrent: persistence.flushCurrent,
    discardAndReload,
    canLeaveCurrentEntry,
    debouncedSave: persistence.debouncedSave,
    entryCommitTargets,
    loadGeneration: () => loadRequestId,
    isLoadInFlight: () => loadInFlight() || persistence.cleaning(),
    isDisposed: persistence.isDisposed,
    dispose,
  };
}
