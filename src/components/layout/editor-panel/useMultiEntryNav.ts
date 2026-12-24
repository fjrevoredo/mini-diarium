import { serialized } from './saveQueue';
import { captureEditorSession, drainEditor, editorSession } from '../../../state/editorSession';
import { getOwner, onCleanup, untrack, type Accessor, type Setter } from 'solid-js';
import {
  createEntry,
  deleteEntry,
  deleteEntryIfEmpty,
  getEntriesForDate,
} from '../../../lib/tauri';
import type { DiaryEntry } from '../../../lib/tauri';
import {
  entriesAddedVersion,
  refreshEntryMembership,
  registerCleanupCallback,
} from '../../../state/entries';
import { createLogger } from '../../../lib/logger';
import { confirmInApp } from '../../../state/confirm-dialog';
import { attachmentPresence } from '../../../state/entryAttachments';
import { useI18n } from '../../../i18n';
import type { EditorEmptyCheckHook } from './useEditorEmptyCheck';
import type { EntryLifecycleHook } from './useEntryLifecycle';
import { clearEntryFromEditor, commitEntryToEditor, resolveEntryHtml } from './entryHydration';

const log = createLogger('Editor');

interface ActiveEditor {
  isDisposed: () => boolean;
  isLoadInFlight: () => boolean;
  selectedDate: () => string;
  pendingEntryId: () => number | null;
  dayEntries: () => DiaryEntry[];
}

// Tracks the latest mounted editor per session so a stale Add from a disposed editor
// can check whether a replacement editor (e.g. Timeline -> Editor) adopted the row.
const activeEditors = new Map<string, ActiveEditor>();

function editorOwnsOrLoads(editor: ActiveEditor, date: string, entryId: number): boolean {
  return untrack(() => {
    if (editor.isDisposed()) return false;
    if (editor.pendingEntryId() === entryId) return true;
    if (editor.dayEntries().some((e) => e.id === entryId)) return true;
    return editor.selectedDate() === date && editor.isLoadInFlight();
  });
}

/**
 * Backend returns entries newest-first; reverse so index 0 = oldest and index N-1 = newest.
 * This makes the counter read "1/N … N/N" in chronological order and puts new entries last.
 * Reads again if an import added entries during the read, so no caller shows the older list.
 */
export async function fetchEntriesOrdered(session: string, date: string): Promise<DiaryEntry[]> {
  const version = entriesAddedVersion();
  const entries = await getEntriesForDate(session, date);
  if (version !== entriesAddedVersion()) return fetchEntriesOrdered(session, date);
  return entries.slice().reverse();
}

/**
 * Note what is deliberately absent: the title/content/wordCount/pendingEntryId/metadata
 * setters. Navigation changes which entry is displayed, and that transition is only ever
 * valid as one atomic commit — so this hook reaches those setters exclusively through
 * `lifecycle.entryCommitTargets` + `commitEntryToEditor`/`clearEntryFromEditor`. Adding
 * a loose setter back here reopens the body-wipe race. See TODO-0089.
 */
export interface UseMultiEntryNavOptions {
  t: ReturnType<typeof useI18n>;
  selectedDate: Accessor<string>;
  dayEntries: Accessor<DiaryEntry[]>;
  setDayEntries: Setter<DiaryEntry[]>;
  currentIndex: Accessor<number>;
  pendingEntryId: Accessor<number | null>;
  isCreatingEntry: Accessor<boolean>;
  setIsCreatingEntry: Setter<boolean>;
  emptyCheck: EditorEmptyCheckHook;
  lifecycle: EntryLifecycleHook;
}

export interface MultiEntryNavHook {
  navigateToEntry: (newIndex: number) => Promise<void>;
  addEntry: () => Promise<void>;
  handleDeleteEntry: () => Promise<void>;
}

export function useMultiEntryNav(opts: UseMultiEntryNavOptions): MultiEntryNavHook {
  const session = captureEditorSession();
  const self: ActiveEditor = {
    isDisposed: opts.lifecycle.isDisposed,
    isLoadInFlight: opts.lifecycle.isLoadInFlight,
    selectedDate: opts.selectedDate,
    pendingEntryId: opts.pendingEntryId,
    dayEntries: opts.dayEntries,
  };
  activeEditors.set(session, self);
  if (getOwner())
    onCleanup(() => {
      if (activeEditors.get(session) === self) activeEditors.delete(session);
    });

  let navToken = 0;
  let addInFlight = false;

  const isAdoptedByActiveEditor = (date: string, entryId: number): boolean => {
    if (editorOwnsOrLoads(self, date, entryId)) return true;
    const active = activeEditors.get(session);
    if (!active || active === self) return false;
    if (active.isDisposed()) {
      activeEditors.delete(session);
      return false;
    }
    return editorOwnsOrLoads(active, date, entryId);
  };

  const cleanupOrphanEntry = async (entryId: number, date: string): Promise<void> => {
    if (editorSession() !== session || isAdoptedByActiveEditor(date, entryId)) return;
    try {
      const deleted = await serialized(session, async () => {
        if (editorSession() !== session || isAdoptedByActiveEditor(date, entryId)) return false;
        return await deleteEntryIfEmpty(session, entryId, '', '');
      });
      if (deleted && editorSession() === session) void refreshEntryMembership();
    } catch {
      log.warn('Failed to clean up uncommitted blank entry');
    }
  };

  const beginNavigation = () => {
    const token = ++navToken;
    const date = opts.selectedDate();
    const generation = opts.lifecycle.loadGeneration();
    const sameContext = () =>
      !opts.lifecycle.isDisposed() &&
      editorSession() === session &&
      date === opts.selectedDate() &&
      generation === opts.lifecycle.loadGeneration();
    const stale = () => token !== navToken || !sameContext();
    return { date, sameContext, stale };
  };

  const navigateToEntry = async (newIndex: number) => {
    const { date, stale } = beginNavigation();
    // Captured before anything below can mutate dayEntries — canLeaveCurrentEntry may
    // delete the *current* entry (never the target), which shifts every later index by
    // one. Re-finding the target by id after the refresh (below) is what keeps the user
    // landing on the entry they actually clicked instead of its new neighbor. See TODO-0104.
    const targetEntryId = opts.dayEntries()[newIndex]?.id ?? null;

    if (targetEntryId === null) return;
    if (!(await opts.lifecycle.canLeaveCurrentEntry('navigateToEntry'))) return;
    if (stale()) return;

    try {
      const refreshed = await fetchEntriesOrdered(session, date);
      if (stale()) return;
      opts.setDayEntries(refreshed);

      // Prefer the target's own id — correct even when canLeaveCurrentEntry deleted the
      // entry that used to sit before it, which the clamp below cannot detect on its own.
      const byId = refreshed.findIndex((e) => e.id === targetEntryId);
      const validIndex = byId >= 0 ? byId : Math.min(newIndex, refreshed.length - 1);
      if (validIndex < 0) {
        clearEntryFromEditor(opts.lifecycle.entryCommitTargets);
        return;
      }

      const entry = refreshed[validIndex];
      // Resolve the body BEFORE committing anything — see commitEntryToEditor.
      const html = await resolveEntryHtml(entry);
      if (stale()) return;
      commitEntryToEditor(opts.lifecycle.entryCommitTargets, entry, html, validIndex);
    } catch (error) {
      log.error('Failed to navigate to entry:', error);
    }
  };

  // Elective transitions use drainEditor. Mandatory locks bypass it, so they
  // must settle a structural change before the lifecycle snapshots the draft.
  const mutate = (operation: () => Promise<void>) =>
    drainEditor(async () => {
      const work = operation();
      const unregister = registerCleanupCallback(async () => {
        navToken++;
        // A rejected delete leaves the original draft dirty for the normal flush.
        await work.catch(() => undefined);
      }, 'before-flush');
      try {
        await work;
      } finally {
        unregister();
      }
    });

  const createAndCommit = async (date: string, stale: () => boolean) => {
    if (stale()) return;
    const entry = await serialized(session, () => createEntry(session, date));
    let committed = false;
    try {
      if (stale()) return;
      const refreshed = await fetchEntriesOrdered(session, date);
      if (stale()) return;
      const index = refreshed.findIndex((e) => e.id === entry.id);
      if (index < 0) return;
      opts.setDayEntries(refreshed);
      commitEntryToEditor(opts.lifecycle.entryCommitTargets, entry, '', index);
      opts.lifecycle.debouncedSave.cancel();
      committed = true;
      void refreshEntryMembership();
    } finally {
      if (!committed) await cleanupOrphanEntry(entry.id, date);
    }
  };

  const addEntry = async () => {
    if (addInFlight || opts.isCreatingEntry()) return;
    // Only allow adding a second entry when the current one has real content.
    // An empty pendingEntryId means no entry yet (typing auto-creates the first one).
    // An empty title+body means the entry hasn't been filled in yet.
    // Attachments count as content (TODO-0114).
    const id = opts.pendingEntryId();
    if (id === null || (opts.emptyCheck.isContentEmpty() && attachmentPresence(id) !== 'has'))
      return;
    const { date, stale } = beginNavigation();
    addInFlight = true;
    opts.setIsCreatingEntry(true);

    try {
      // Ask before silently erasing real content (TODO-0104). Structural consistency with
      // navigateToEntry/toggleLock — the isContentEmpty() gate above already keeps this
      // guard's delete branch unreachable through normal UI flow.
      if (!(await opts.lifecycle.canLeaveCurrentEntry('addEntry'))) return;
      if (stale()) return;

      await mutate(() => createAndCommit(date, stale));
    } catch (error) {
      log.error('Failed to add entry:', error);
    } finally {
      addInFlight = false;
      opts.setIsCreatingEntry(false);
    }
  };

  const handleDeleteEntry = async () => {
    if (opts.dayEntries().length <= 1) return;

    const entryToDelete = opts.dayEntries()[opts.currentIndex()];
    if (!entryToDelete || entryToDelete.id !== opts.pendingEntryId()) return;
    const { date, sameContext, stale } = beginNavigation();
    const confirmed = await confirmInApp(opts.t('editor.deleteConfirmMessage'), {
      title: opts.t('editor.deleteConfirmTitle'),
    });

    if (!confirmed || stale() || opts.pendingEntryId() !== entryToDelete.id) return;

    try {
      const index = opts.currentIndex();
      await mutate(async () => {
        if (stale() || opts.pendingEntryId() !== entryToDelete.id) return;
        // Keep the dirty revision and hydration until the database confirms deletion.
        // On failure the next cleanup can still save the draft.
        opts.lifecycle.debouncedSave.cancel();
        await serialized(session, () => deleteEntry(session, entryToDelete.id));
        if (!opts.lifecycle.isDisposed() && editorSession() === session)
          void refreshEntryMembership();
        if (sameContext() && opts.pendingEntryId() === entryToDelete.id) {
          clearEntryFromEditor(opts.lifecycle.entryCommitTargets);
          opts.setDayEntries(opts.dayEntries().filter((e) => e.id !== entryToDelete.id));
        }
      });
      if (stale()) return;

      const refreshed = await fetchEntriesOrdered(session, date);
      if (stale()) return;

      if (refreshed.length === 0) {
        opts.setDayEntries([]);
      } else {
        const newIndex = Math.min(index, refreshed.length - 1);
        const entry = refreshed[newIndex];
        // Resolve the body BEFORE committing anything — see commitEntryToEditor.
        const html = await resolveEntryHtml(entry);
        if (stale()) return;
        opts.setDayEntries(refreshed);
        commitEntryToEditor(opts.lifecycle.entryCommitTargets, entry, html, newIndex);
      }
    } catch (error) {
      log.error('Failed to delete entry:', error);
    }
  };

  return { navigateToEntry, addEntry, handleDeleteEntry };
}
