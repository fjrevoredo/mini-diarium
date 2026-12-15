import { invoke } from '@tauri-apps/api/core';

/** The daily headings of the open journal, in their order. */
export async function getDailyHeadings(): Promise<string[]> {
  return await invoke('get_daily_headings');
}

/**
 * Replaces the daily headings and returns the list as stored (each heading trimmed). The
 * backend refuses the write when `session` is not the session of the open journal.
 */
export async function setDailyHeadings(
  session: string,
  headings: readonly string[],
): Promise<string[]> {
  return await invoke('set_daily_headings', { session, headings });
}
