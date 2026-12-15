import { createSignal } from 'solid-js';
import {
  resetEntriesState,
  loadEntryDates,
  executeReloadCallbacks,
  refreshLockedDates,
} from './entries';
import { resetSearchState } from './search';
import { resetUiState } from './ui';
import { resetTagsState, loadAllTags } from './tags';
import { resetTemplatesState, loadDailyHeadings } from './templates';
import { resetEntryAttachmentsState } from './entryAttachments';
import { resetConfirmDialogState } from './confirm-dialog';
import { resetSupportMilestoneState } from './support-milestone';

const [hasFocusedEditorOnUnlock, setHasFocusedEditorOnUnlock] = createSignal(false);

export function resetSessionState(): void {
  resetEntriesState();
  resetSearchState();
  resetUiState();
  resetTagsState();
  resetTemplatesState();
  resetEntryAttachmentsState();
  resetConfirmDialogState();
  resetSupportMilestoneState();
  setHasFocusedEditorOnUnlock(false);
}

/**
 * Rehydrates entry-derived state after the live journal's content changed underneath the
 * app without a lock/unlock cycle — currently only a whole-journal restore (Task 4.2).
 *
 * Deliberately **not** `resetSessionState()`: that also calls `resetUiState()`, which sets
 * `setIsPreferencesOpen(false)` — closing the very Backups panel that is about to show the
 * restore's success message naming the safety snapshot. UI state (open overlays, the
 * selected date) is left alone; only entry-, search-, and tag-derived state and the
 * daily headings are cleared and refetched. The editor itself is not touched directly — `executeReloadCallbacks()` tells it
 * to discard its held entry and re-fetch, never to flush, since flushing here would write
 * pre-restore content back over the restored entry.
 */
export async function refreshAfterRestore(): Promise<void> {
  resetEntriesState();
  resetSearchState();
  resetTagsState();
  resetTemplatesState();
  resetEntryAttachmentsState();
  await Promise.all([
    executeReloadCallbacks(),
    loadEntryDates(),
    refreshLockedDates(),
    loadAllTags(),
    loadDailyHeadings(),
  ]);
}

export { hasFocusedEditorOnUnlock, setHasFocusedEditorOnUnlock };
