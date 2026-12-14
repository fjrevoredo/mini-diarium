import { serialized } from './saveQueue';
import { captureEditorSession } from '../../../state/editorSession';
import { type Accessor, type Setter } from 'solid-js';
import { createEntry, deleteEntry, getEntriesForDate } from '../../../lib/tauri';
import type { DiaryEntry } from '../../../lib/tauri';
import { refreshEntryMembership } from '../../../state/entries';
import { createLogger } from '../../../lib/logger';
import { confirmInApp } from '../../../state/confirm-dialog';
import { attachmentPresence } from '../../../state/entryAttachments';
import { useI18n } from '../../../i18n';
import type { EditorEmptyCheckHook } from './useEditorEmptyCheck';
import type { EntryLifecycleHook } from './useEntryLifecycle';
import { clearEntryFromEditor, commitEntryToEditor, resolveEntryHtml } from './entryHydration';

const log = createLogger('Editor');

/**
 * Backend returns entries newest-first; reverse so index 0 = oldest and index N-1 = newest.
 * This makes the counter read "1/N … N/N" in chronological order and puts new entries last.
 */
export async function fetchEntriesOrdered(session: string, date: string): Promise<DiaryEntry[]> {
  const entries = await getEntriesForDate(session, date);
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
  let navToken = 0;
  let addInFlight = false;

  const beginNavigation = () => {
    const token = ++navToken;
    const date = opts.selectedDate();
    const generation = opts.lifecycle.loadGeneration();
    const stale = () =>
      opts.lifecycle.isDisposed() ||
      token !== navToken ||
      date !== opts.selectedDate() ||
      generation !== opts.lifecycle.loadGeneration();
    return { date, stale };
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

      const newEntry = await serialized(session, () => createEntry(session, date));
      if (!opts.lifecycle.isDisposed()) void refreshEntryMembership();
      if (stale()) return;

      const refreshed = await fetchEntriesOrdered(session, date);
      if (stale()) return;

      opts.setDayEntries(refreshed);
      // New entry is newest-first, so it should be at index 0 in the raw list;
      // after reversal the index depends on position — look it up by id.
      const idx = refreshed.findIndex((e) => e.id === newEntry.id);
      if (idx < 0) return;

      // A brand-new entry is blank by definition, so its body needs no resolution:
      // the empty document IS its content, and the commit is atomic on its own.
      commitEntryToEditor(opts.lifecycle.entryCommitTargets, newEntry, '', idx);
      // Cancel any previously queued debounced save from the current entry before
      // switching to the new blank entry — prevents saving the wrong entry data.
      opts.lifecycle.debouncedSave.cancel();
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
    const { date, stale } = beginNavigation();
    const confirmed = await confirmInApp(opts.t('editor.deleteConfirmMessage'), {
      title: opts.t('editor.deleteConfirmTitle'),
    });

    if (!confirmed || stale() || opts.pendingEntryId() !== entryToDelete.id) return;

    try {
      // The entry is about to disappear — do not let a queued save fire against it.
      opts.lifecycle.debouncedSave.cancel();
      const index = opts.currentIndex();
      await serialized(session, () => deleteEntry(session, entryToDelete.id));
      if (!opts.lifecycle.isDisposed()) void refreshEntryMembership();
      if (stale()) return;
      // Do not leave a deleted id editable if the subsequent read fails.
      clearEntryFromEditor(opts.lifecycle.entryCommitTargets);
      opts.setDayEntries(opts.dayEntries().filter((e) => e.id !== entryToDelete.id));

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
