import { createImmediateBoolean, createImmediateValue } from '../lib/createImmediateValue';
import type { SearchResult } from '../lib/tauri';
import { containsCjk } from '../lib/cjk';

const MIN_QUERY_LENGTH_DEFAULT = 3;
const MIN_QUERY_LENGTH_CJK = 1;

/**
 * Whether a raw (untrimmed) search query meets the minimum length to search.
 * The minimum drops to 1 character for queries containing CJK text (many complete
 * Chinese/Japanese words/phrases are 1-2 characters) and stays at 3 otherwise.
 */
export function meetsMinQueryLength(query: string): boolean {
  const trimmed = query.trim();
  const min = containsCjk(trimmed) ? MIN_QUERY_LENGTH_CJK : MIN_QUERY_LENGTH_DEFAULT;
  return trimmed.length >= min;
}

// The identity of each request changes synchronously, including clear/reopen
// with identical text. A stale completion must lose ownership before debounce.
const [searchRequest, publishRequest] = createImmediateValue<readonly [string]>(['']);
const searchQuery = () => searchRequest()[0];

function setSearchQuery(query: string): void {
  publishRequest([query]);
  setSearchResults([]);
  setTotalMatches(0);
  setFocusedResultIndex(-1);
  setIsSearching(meetsMinQueryLength(query));
}

// Search results
const [searchResults, setSearchResults] = createImmediateValue<SearchResult[]>([]);

// Loading state
const [isSearching, setIsSearching] = createImmediateBoolean(false);

// Total matches before MAX_RESULTS truncation
const [totalMatches, setTotalMatches] = createImmediateValue<number>(0);

// Keyboard navigation: -1 means input focused, ≥0 means result at that index is focused
const [focusedResultIndex, setFocusedResultIndex] = createImmediateValue<number>(-1);

export function resetSearchState(): void {
  setSearchQuery('');
}

export {
  searchRequest,
  searchQuery,
  setSearchQuery,
  searchResults,
  setSearchResults,
  isSearching,
  setIsSearching,
  totalMatches,
  setTotalMatches,
  focusedResultIndex,
  setFocusedResultIndex,
};
