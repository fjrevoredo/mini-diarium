import { createEffect, onSettled } from 'solid-js';
import { X } from '@lucide/solid';
import {
  searchQuery,
  searchRequest,
  resetSearchState,
  setSearchQuery,
  searchResults,
  setSearchResults,
  setIsSearching,
  setTotalMatches,
  focusedResultIndex,
  setFocusedResultIndex,
  meetsMinQueryLength,
} from '../../state/search';
import { searchEntries } from '../../lib/tauri';
import { debounce } from '../../lib/debounce';
import { createLogger } from '../../lib/logger';
import { useI18n } from '../../i18n';

const log = createLogger('Search');

export default function SearchBar() {
  const t = useI18n();

  let inputRef: HTMLInputElement | undefined;

  const performSearch = async (request: ReturnType<typeof searchRequest>) => {
    if (request !== searchRequest()) return;
    const [query] = request;
    try {
      const { results, totalMatches } = await searchEntries(query);
      if (request !== searchRequest()) return;
      setSearchResults(results);
      setTotalMatches(totalMatches);
    } catch (error) {
      if (request !== searchRequest()) return;
      log.error('Search failed:', error);
      setSearchResults([]);
      setTotalMatches(0);
    } finally {
      if (request === searchRequest()) setIsSearching(false);
    }
  };

  const debouncedSearch = debounce(performSearch, 500);

  createEffect(searchRequest, (request) => {
    if (meetsMinQueryLength(request[0])) debouncedSearch(request);
    return () => debouncedSearch.cancel();
  });

  // When keyboard focus returns to the input (index -1), actually focus the element.
  createEffect(focusedResultIndex, (index) => {
    if (index === -1) {
      inputRef?.focus();
    }
  });

  const handleInput = (e: InputEvent) => {
    const target = e.target as HTMLInputElement;
    setSearchQuery(target.value);
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'ArrowDown' && searchResults().length > 0) {
      e.preventDefault();
      setFocusedResultIndex(0);
    }
  };

  const handleClear = () => {
    resetSearchState();
    inputRef?.focus();
  };

  onSettled(() => resetSearchState);

  return (
    <div class="relative">
      <div class="relative">
        <input
          ref={inputRef}
          type="text"
          value={searchQuery()}
          onInput={handleInput}
          onKeyDown={handleKeyDown}
          placeholder={t('search.placeholder')}
          class="w-full rounded-md border border-primary bg-primary text-primary px-3 py-2 pr-8 text-sm focus:border-blue-500 focus:outline-none focus:ring-1 focus:ring-blue-500 placeholder-tertiary"
        />
        {searchQuery() && (
          <button
            onClick={handleClear}
            class="absolute right-2 top-1/2 -translate-y-1/2 rounded p-1 text-tertiary hover:bg-hover hover:text-secondary"
            aria-label={t('search.clearAria')}
          >
            <X size={16} />
          </button>
        )}
      </div>
    </div>
  );
}
