import { invoke } from '@tauri-apps/api/core';

// Read only at session boundaries, never to authorize already queued work.
export async function readEditorSession(): Promise<string | null> {
  const id = await invoke<string | null>('editor_session');
  if (id !== null && (typeof id !== 'string' || !/^[1-9]\d*$/.test(id)))
    throw new Error('Invalid editor session');
  return id;
}

// Entry commands
export interface EntryMetadata {
  fontFamily?: string | null;
  fontSize?: number | null;
}

export interface DiaryEntry {
  id: number;
  date: string;
  title: string;
  text: string;
  word_count: number;
  date_created: string;
  date_updated: string;
  metadata?: EntryMetadata | null;
  /** UX-only lock against accidental edits — not a security boundary. See TODO-0071. */
  locked: boolean;
}

export async function createEntry(session: string, date: string): Promise<DiaryEntry> {
  return await invoke('create_entry', { session, date });
}

export async function saveEntry(
  session: string,
  id: number,
  title: string,
  text: string,
  metadata?: EntryMetadata | null,
): Promise<'Saved' | 'ProtectedClear'> {
  return await invoke('save_entry', { session, id, title, text, metadata: metadata ?? null });
}

export async function getEntriesForDate(session: string, date: string): Promise<DiaryEntry[]> {
  return await invoke('get_entries_for_date', { session, date });
}

export async function deleteEntryIfEmpty(
  session: string,
  id: number,
  title: string,
  text: string,
): Promise<boolean> {
  return await invoke('delete_entry_if_empty', { session, id, title, text });
}

export async function deleteEntry(session: string, id: number): Promise<void> {
  await invoke('delete_entry', { session, id });
}

/** Read-only: whether an entry's on-disk row currently holds real content. See TODO-0104. */
export async function entryHasContent(session: string, id: number): Promise<boolean> {
  return await invoke('entry_has_content', { session, id });
}

/** Toggle the per-entry lock flag. Targeted UPDATE — does not re-encrypt entry content. */
export async function setEntryLocked(session: string, id: number, locked: boolean): Promise<void> {
  await invoke('set_entry_locked', { session, id, locked });
}

/** Distinct dates (YYYY-MM-DD) that have at least one locked entry — feeds indicators. */
export async function getLockedEntryDates(): Promise<string[]> {
  return await invoke('get_locked_entry_dates');
}

export async function getAllEntryDates(): Promise<string[]> {
  return await invoke('get_all_entry_dates');
}

// Timeline view — lightweight list of all entries (date, title, short preview).
// The full decrypted text never crosses this boundary; preview is built in Rust.
export interface TimelineEntry {
  id: number;
  date: string;
  title: string;
  preview: string;
  /** UX-only lock flag — drives the passive timeline lock indicator. */
  locked: boolean;
  /** Ids of the entry's tags. Resolve names from `allTags()` (ids of deleted tags drop out). */
  tag_ids: number[];
}

export async function getTimelineEntries(): Promise<TimelineEntry[]> {
  return await invoke('get_timeline_entries');
}

export interface WordCountRecalculationResult {
  scanned: number;
  updated: number;
  skipped_locked: number;
}

/** Manual, on-demand bulk word-count recalculation. Skips locked entries. See TODO-0111. */
export async function recalculateWordCounts(): Promise<WordCountRecalculationResult> {
  return await invoke('recalculate_word_counts');
}
