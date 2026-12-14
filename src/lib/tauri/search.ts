import { invoke } from '@tauri-apps/api/core';

export async function cancelSearch(): Promise<void> {
  await invoke('cancel_search');
}

// Search commands
export interface SearchResult {
  id: number;
  date: string;
  title: string;
  snippet: string;
}

export interface SearchResponse {
  results: SearchResult[];
  /** Count of matching entries BEFORE truncation to MAX_RESULTS (200). */
  totalMatches: number;
}

export async function searchEntries(query: string, session: string): Promise<SearchResponse> {
  return await invoke('search_entries', { query, session });
}
