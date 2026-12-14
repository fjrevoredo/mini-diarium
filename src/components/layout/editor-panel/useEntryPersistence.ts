import { revisions, setSaveNotice, type SaveReceipt } from './saveQueue';
import { captureEditorSession, editorSession } from '../../../state/editorSession';
import { createSignal, untrack, type Accessor, type Setter } from 'solid-js';
import type { Editor } from '@tiptap/core';
import { saveEntry, deleteEntryIfEmpty } from '../../../lib/tauri';
import type { DiaryEntry, EntryMetadata } from '../../../lib/tauri';
import { debounce } from '../../../lib/debounce';
import { entryContentChanged, refreshEntryMembership, setIsSaving } from '../../../state/entries';
import { createLogger } from '../../../lib/logger';
import { computeIsEmpty } from './useEditorEmptyCheck';
import { entryHasAttachments } from '../../../state/entryAttachments';

const log = createLogger('Editor');

/**
 * The save-vs-delete decision: blank title, blank body, and no attachments. An entry with
 * attachments is kept and saved even when its text is cleared (TODO-0114).
 *
 * `title`/`isEmpty` come from the caller's snapshot. Attachments are not part of the editor
 * snapshot, so they are resolved here per entry id: from the loaded list when it belongs to
 * this entry, otherwise from the backend — never from whatever list happens to be loaded.
 */
export async function isBlankEntry(
  entryId: number,
  title: string,
  isEmpty: boolean,
): Promise<boolean> {
  if (title.trim() !== '' || !isEmpty) return false;
  return !(await entryHasAttachments(entryId));
}

/**
 * A write payload captured atomically from live state. Safe to carry across an await:
 * every field belongs to the same entry, at the same instant, including the save-vs-delete
 * decision (`isEmpty`) and the metadata written alongside the body. See TODO-0089.
 */
export interface SaveSnapshot {
  entryId: number;
  title: string;
  content: string;
  isEmpty: boolean;
  metadata: EntryMetadata | null;
}

export type DebouncedSaveFn = ((
  entryId: number,
  titleArg: string,
  contentArg: string,
  isEmptyArg: boolean,
  metadataArg: EntryMetadata | null,
) => void) & {
  cancel: () => void;
};

export interface UseEntryPersistenceOptions {
  editorInstance: Accessor<Editor | null>;
  title: Accessor<string>;
  content: Accessor<string>;
  pendingEntryId: Accessor<number | null>;
  entryMetadata: Accessor<EntryMetadata | null>;
  dayEntries: Accessor<DiaryEntry[]>;
  setDayEntries: Setter<DiaryEntry[]>;
  /**
   * Decides which entry the editor shows once an auto-delete has removed the one it was
   * displaying. The coordinator owns the data refresh (`dayEntries`, `entryDates`) and
   * hands over only that decision — the reconcile needs `currentIndex` and the atomic
   * commit helpers, which belong to the lifecycle hook.
   *
   * `isStale()` re-checks the coordinator's disposal/request guard: the callback awaits
   * an image resolve of its own, and a commit that lands after a newer write has
   * superseded this one is exactly the wrong-context write TODO-0089 removed.
   */
  onEmptyEntryDeleted: (remaining: DiaryEntry[], isStale: () => boolean) => Promise<void>;
}

export interface EntryPersistenceHook {
  /**
   * Debounced save. The emptiness decision and the metadata travel with the payload
   * (captured at the keystroke that queued it) instead of being re-read when the timer
   * fires 500 ms later — a live re-read is how a destroyed editor or a reset content()
   * signal used to turn a real edit into a delete. See TODO-0089.
   */
  debouncedSave: DebouncedSaveFn;
  /**
   * The single entry point for every "flush before navigating away" path: cancels the
   * debounce and persists the current revision when dirty. The id and payload
   * are captured together before the first await so they cannot drift apart.
   */
  flushCurrent: (path: string) => Promise<void>;
  captureCurrentSnapshot: () => SaveSnapshot | null;
  writeSnapshot: (snap: SaveSnapshot, path: string, created?: boolean) => Promise<void>;
  /** Records the entry whose body has actually reached the editor. */
  setHydratedEntryId: (id: number | null) => void;
  getHydratedEntryId: () => number | null;
  dirty: () => boolean;
  cleaning: Accessor<boolean>;
  isDisposed: () => boolean;
  /** Flips the disposal flag and invalidates every in-flight write. */
  markDisposed: () => void;
}

/**
 * Owns the write path: snapshot capture, the hydration identity guard, the debounce, and
 * the save-vs-delete decision. Split out of `useEntryLifecycle` so neither half exceeds
 * the 350-line hook limit and so the delete branch is directly testable.
 *
 * The lifecycle hook keeps load/creation/teardown orchestration and drives this
 * coordinator; nothing else may reach it.
 */
export function useEntryPersistence(opts: UseEntryPersistenceOptions): EntryPersistenceHook {
  const session = captureEditorSession();
  let disposed = false;
  const isDisposed = () => disposed || editorSession() !== session;
  let saveRequestId = 0;
  let record = revisions();
  /**
   * The entry whose body has actually been applied to the editor. `pendingEntryId` alone
   * is not enough: it says which entry we *intend* to edit, this says which entry the
   * document in front of the user actually is. A write is only allowed when they agree.
   */
  let hydratedEntryId: number | null = null;
  let pendingSnapshot: SaveSnapshot | null = null;

  /**
   * Snapshots the editor's current state, or returns null when there is nothing safe to
   * write. Reads are synchronous and untracked so the result can be carried across an
   * await and used from a tracking scope alike.
   */
  const captureCurrentSnapshot = (): SaveSnapshot | null =>
    untrack(() => {
      const entryId = opts.pendingEntryId();
      if (entryId === null) return null;
      if (hydratedEntryId !== entryId) {
        log.warn(
          `snapshot: entry ${entryId} is not hydrated (hydrated=${hydratedEntryId}) — skipping flush`,
        );
        return null;
      }
      const edInst = opts.editorInstance();
      // Read the TipTap document directly rather than the content() signal — node-attribute
      // transactions (alignment) may not have propagated to the signal yet. Falls back to
      // the signal once the editor is destroyed, which is already the case during dispose()
      // in dev builds but not in release ones (see src/CLAUDE.md gotcha #11).
      const live = edInst && !edInst.isDestroyed ? edInst : null;
      // Solid 2 may still have the final signal write staged when teardown destroys
      // TipTap. The debounce already captured that edit synchronously with its id.
      if (!live && pendingSnapshot?.entryId === entryId) return pendingSnapshot;
      const content = live ? live.getHTML() : opts.content();
      return {
        entryId,
        title: opts.title(),
        content,
        isEmpty: computeIsEmpty(live, content),
        metadata: opts.entryMetadata(),
      };
    });

  const write = async (snap: SaveSnapshot, allowDelete: boolean): Promise<SaveReceipt> => {
    const { entryId, title, content, isEmpty, metadata } = snap;
    if (allowDelete && (await isBlankEntry(entryId, title, isEmpty))) {
      if (!(await deleteEntryIfEmpty(session, entryId, title, content))) return 'refused';
      if (session === editorSession()) void refreshEntryMembership();
      return 'deleted';
    }
    const result = await saveEntry(session, entryId, title, content, metadata);
    if (result === 'ProtectedClear') return 'protected';
    if (result !== 'Saved') return 'failed';
    if (session === editorSession()) entryContentChanged();
    return 'saved';
  };

  const persist = async (
    snap: SaveSnapshot,
    path: string,
    allowDelete = true,
  ): Promise<SaveReceipt> => {
    const owner = record;
    const requestId = ++saveRequestId;
    const stale = () => isDisposed() || owner !== record || requestId !== saveRequestId;
    if (!stale()) setIsSaving(true);
    const receipt = await owner.submit(session, () => write(snap, allowDelete));
    if (stale()) return receipt;
    setIsSaving(false);
    if (receipt === 'failed') {
      setSaveNotice('failed');
      log.warn(path + ': entry save failed');
      return receipt;
    }
    if (receipt === 'protected' || receipt === 'refused') {
      setSaveNotice('protected');
      return receipt;
    }
    setSaveNotice(null);
    // Refresh failures do not change the durable receipt.
    try {
      if (receipt === 'deleted') {
        const remaining = opts.dayEntries().filter((e) => e.id !== snap.entryId);
        opts.setDayEntries(remaining);
        await opts.onEmptyEntryDeleted(remaining, stale);
      }
    } catch {
      log.warn('Entry saved but refresh failed');
    }
    return receipt;
  };

  const [cleanups, setCleanups] = createSignal(0);
  const writeSnapshot = async (
    snap: SaveSnapshot,
    path: string,
    created = false,
  ): Promise<void> => {
    if (editorSession() !== session) return;
    if (created) record.edit();
    if (!record.dirty()) return;
    // A native timeout can release the outer exit guard before a destructive
    // request settles. Keep this editor inert until its identity is reconciled.
    const cleanup = snap.isEmpty && !snap.title.trim();
    if (cleanup) setCleanups((n) => n + 1);
    try {
      const result = await persist(snap, path);
      if (result === 'failed') throw new Error('Entry save failed');
    } finally {
      if (cleanup) setCleanups((n) => n - 1);
    }
  };

  // A delete receipt cannot safely replace an editable document. Keep the
  // placeholder and its dirty revision until navigation or close drains it.
  const scheduleSave = debounce(async (snap: SaveSnapshot) => {
    if (await isBlankEntry(snap.entryId, snap.title, snap.isEmpty)) return;
    if (pendingSnapshot !== snap || isDisposed() || hydratedEntryId !== snap.entryId) return;
    pendingSnapshot = null;
    await persist(snap, 'debouncedSave', false);
  }, 500);
  const debouncedSave: DebouncedSaveFn = Object.assign(
    (
      entryId: number,
      title: string,
      content: string,
      isEmpty: boolean,
      metadata: EntryMetadata | null,
    ) => {
      if (isDisposed() || hydratedEntryId !== entryId) return;
      record.edit();
      setSaveNotice(null);
      pendingSnapshot = { entryId, title, content, isEmpty, metadata };
      scheduleSave(pendingSnapshot);
    },
    {
      cancel: () => {
        pendingSnapshot = null;
        scheduleSave.cancel();
      },
    },
  );

  /**
   * Cancels the pending debounce, snapshots the live editor state, and writes it.
   *
   * Every signal read happens synchronously and untracked: callers include
   * loadEntriesForDate, which runs inside a createEffect, and a tracked read of
   * pendingEntryId/title/content there would make the load re-fire on every keystroke
   * (reactive loop).
   */
  const flushCurrent = async (path: string): Promise<void> => {
    const snap = captureCurrentSnapshot();
    debouncedSave.cancel();
    if (snap === null || isDisposed()) return;
    const owner = record;
    // Unfilled placeholder entries still need the existing guarded cleanup on leave.
    if (!owner.dirty()) {
      if (opts.dayEntries().some((e) => e.id === snap.entryId && e.locked)) return;
      if (!(await isBlankEntry(snap.entryId, snap.title, snap.isEmpty))) return;
      if (owner !== record || isDisposed() || owner.dirty()) return;
      owner.edit();
    }
    await untrack(() => writeSnapshot(snap, path));
  };

  return {
    debouncedSave,
    flushCurrent,
    captureCurrentSnapshot,
    writeSnapshot,
    setHydratedEntryId: (id) => {
      debouncedSave.cancel();
      hydratedEntryId = id;
      record = revisions();
      setSaveNotice(null);
      setIsSaving(false);
    },
    getHydratedEntryId: () => hydratedEntryId,
    dirty: () => record.dirty(),
    cleaning: () => cleanups() > 0,
    isDisposed,
    markDisposed: () => {
      disposed = true;
      // Invalidate every in-flight write so a late continuation cannot touch UI state
      // after teardown.
      saveRequestId += 1;
    },
  };
}
