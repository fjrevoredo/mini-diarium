import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { fireEvent } from '@solidjs/testing-library';
import { flush } from 'solid-js';
import { renderWithI18n } from '../../test/i18n-test-utils';
import type { SearchResult, SearchResponse } from '../../lib/tauri';

// ── Hoisted mocks ─────────────────────────────────────────────────────────────

const harness = vi.hoisted(() => {
  type Deferred = {
    resolve: (value: SearchResponse) => void;
    reject: (reason?: unknown) => void;
  };
  const deferreds: Deferred[] = [];
  // Each searchEntries() call returns a fresh deferred promise so the test can
  // resolve/reject them in any order.
  const searchEntries = vi.fn(() => {
    let resolve!: (value: SearchResponse) => void;
    let reject!: (reason?: unknown) => void;
    const promise = new Promise<SearchResponse>((res, rej) => {
      resolve = res;
      reject = rej;
    });
    deferreds.push({ resolve, reject });
    return promise;
  });
  return { deferreds, searchEntries, cancelSearch: vi.fn(async () => undefined), session: '42' };
});

vi.mock('../../state/editorSession', () => ({ editorSession: () => harness.session }));
vi.mock('../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri');
  return { ...actual, cancelSearch: harness.cancelSearch, searchEntries: harness.searchEntries };
});

// ── Import-after-mock ─────────────────────────────────────────────────────────

import SearchBar from './SearchBar';
import {
  setSearchQuery,
  setSearchResults,
  setTotalMatches,
  searchResults,
  totalMatches,
  isSearching,
  focusedResultIndex,
  setFocusedResultIndex,
  resetSearchState,
} from '../../state/search';

// ── Helpers ───────────────────────────────────────────────────────────────────

function makeResult(id: number, title: string): SearchResult {
  return { id, date: '2026-04-23', title, snippet: `<mark>${title}</mark>` };
}

async function advance(ms = 0) {
  flush();
  await vi.advanceTimersByTimeAsync(ms);
  flush();
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  vi.clearAllMocks();
  harness.deferreds.length = 0;
  harness.session = '42';
  resetSearchState();
});

afterEach(() => {
  resetSearchState();
  vi.useRealTimers();
});

// ── Tests ─────────────────────────────────────────────────────────────────────

describe('SearchBar stale-response guard', () => {
  it('cancels a dispatched scan when the request is replaced or cleared', async () => {
    renderWithI18n(() => <SearchBar />);
    setSearchQuery('alpha');
    await advance(500);
    setSearchQuery('beta');
    await advance();
    expect(harness.cancelSearch).toHaveBeenCalledTimes(1);
    await advance(500);
    resetSearchState();
    await advance();
    expect(harness.cancelSearch).toHaveBeenCalledTimes(2);
  });

  it('keeps the session captured before debounce and rejects late replies', async () => {
    renderWithI18n(() => <SearchBar />);
    setSearchQuery('alpha');
    await advance(500);
    harness.session = '43';
    harness.deferreds[0].resolve({ results: [makeResult(1, 'old')], totalMatches: 1 });
    await advance();
    expect(searchResults()).toEqual([]);
    setSearchQuery('beta');
    await advance(499);
    harness.session = '44';
    await advance(1);
    expect(harness.searchEntries).toHaveBeenCalledTimes(1);
  });

  it.each(['resolve', 'reject'])(
    'invalidates an old %s before the replacement dispatches',
    async (outcome) => {
      renderWithI18n(() => <SearchBar />);
      setSearchQuery('alpha');
      await advance(500);
      expect(isSearching()).toBe(true);
      setSearchQuery('beta');
      expect(isSearching()).toBe(true);
      const old = harness.deferreds[0];
      if (outcome === 'resolve')
        old.resolve({ results: [makeResult(1, 'alpha')], totalMatches: 1 });
      else old.reject(new Error('obsolete'));
      await advance(499);
      expect(harness.searchEntries).toHaveBeenCalledTimes(1);
      expect(isSearching()).toBe(true);
      expect(searchResults()).toEqual([]);
      expect(totalMatches()).toBe(0);
      await advance(1);
      expect(harness.searchEntries).toHaveBeenLastCalledWith('beta', '42');
      expect(isSearching()).toBe(true);
    },
  );

  it('removes selectable hits immediately and cancels queued work on reset', async () => {
    renderWithI18n(() => <SearchBar />);
    setSearchQuery('alpha');
    await advance(500);
    harness.deferreds[0].resolve({ results: [makeResult(1, 'alpha')], totalMatches: 1 });
    await advance();
    setFocusedResultIndex(0);
    setSearchQuery('beta');
    expect(searchResults()).toEqual([]);
    expect(totalMatches()).toBe(0);
    expect(focusedResultIndex()).toBe(-1);
    await advance(499);
    resetSearchState();
    await advance(500);
    expect(harness.searchEntries).toHaveBeenCalledTimes(1);
  });

  it('does not restore a previous session after reopening with the same query', async () => {
    const { unmount } = renderWithI18n(() => <SearchBar />);
    setSearchQuery('東');
    await advance(500);
    unmount();
    renderWithI18n(() => <SearchBar />);
    setSearchQuery('東');
    harness.deferreds[0].resolve({ results: [makeResult(1, 'old')], totalMatches: 1 });
    await advance(500);
    expect(harness.searchEntries).toHaveBeenCalledTimes(2);
    expect(searchResults()).toEqual([]);
    expect(isSearching()).toBe(true);
  });

  it('ignores a stale resolve so the newer query wins', async () => {
    renderWithI18n(() => <SearchBar />);
    await advance();

    // Start query A.
    setSearchQuery('alpha');
    await advance(500);
    // Start query B.
    setSearchQuery('beta');
    await advance(500);

    expect(harness.deferreds).toHaveLength(2);
    const [deferredA, deferredB] = harness.deferreds;
    const resultsB = [makeResult(2, 'beta')];
    const resultsA = [makeResult(1, 'alpha')];

    // Resolve B (newest) first — it commits.
    deferredB.resolve({ results: resultsB, totalMatches: resultsB.length });
    await advance();
    // Then resolve A (stale) — must be ignored.
    deferredA.resolve({ results: resultsA, totalMatches: resultsA.length });
    await advance();

    expect(searchResults()).toEqual(resultsB);
    // The stale resolve's finally guard must not leave isSearching stuck on.
    expect(isSearching()).toBe(false);
  });

  it('ignores a stale rejection so it cannot clobber the newer success', async () => {
    renderWithI18n(() => <SearchBar />);
    await advance();

    setSearchQuery('alpha');
    await advance(500);
    setSearchQuery('beta');
    await advance(500);

    expect(harness.deferreds).toHaveLength(2);
    const [deferredA, deferredB] = harness.deferreds;
    const resultsB = [makeResult(2, 'beta')];

    // Newer query B succeeds and commits.
    deferredB.resolve({ results: resultsB, totalMatches: resultsB.length });
    await advance();
    // Older query A rejects afterwards — its catch must bail before setSearchResults([]).
    deferredA.reject(new Error('stale failure'));
    await advance();

    expect(searchResults()).toEqual(resultsB);
    expect(isSearching()).toBe(false);
  });

  it.each([
    { name: 'the search closes', stop: (unmount: () => void) => unmount() },
    { name: 'the query is cleared', stop: () => setSearchQuery('') },
  ])('ignores a reply that arrives after $name', async ({ stop }) => {
    const { unmount } = renderWithI18n(() => <SearchBar />);
    setSearchQuery('alpha');
    await advance(500);
    expect(harness.deferreds).toHaveLength(1);

    // Locking the journal closes the search, so a late reply would put decrypted
    // snippets back into shared state.
    stop(unmount);
    await advance();
    harness.deferreds[0].resolve({ results: [makeResult(1, 'alpha')], totalMatches: 1 });
    await advance();

    expect(searchResults()).toEqual([]);
    expect(totalMatches()).toBe(0);
    expect(isSearching()).toBe(false);
  });

  it('clears results and totalMatches on a non-stale rejection', async () => {
    renderWithI18n(() => <SearchBar />);
    await advance();

    // Pre-populate so we can verify they are cleared on rejection.
    setSearchResults([makeResult(1, 'old result')]);
    setTotalMatches(1);

    setSearchQuery('alpha');
    await advance(500);

    expect(harness.deferreds).toHaveLength(1);
    harness.deferreds[0].reject(new Error('server error'));
    await advance();

    expect(searchResults()).toEqual([]);
    expect(totalMatches()).toBe(0);
    expect(isSearching()).toBe(false);
  });
});

describe('SearchBar keyboard navigation', () => {
  it('ArrowDown on the input sets focusedResultIndex to 0 when results exist', () => {
    const { container } = renderWithI18n(() => <SearchBar />);
    // Set results AFTER mount so the component's initial clear-on-empty-query effect
    // doesn't overwrite them before we dispatch the keydown.
    setSearchResults([makeResult(1, 'alpha'), makeResult(2, 'beta')]);
    setTotalMatches(2);
    flush();
    const input = container.querySelector('input')!;
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    flush();
    expect(focusedResultIndex()).toBe(0);
  });

  it('ArrowDown on the input does nothing when there are no results', () => {
    const { container } = renderWithI18n(() => <SearchBar />);
    const input = container.querySelector('input')!;
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(focusedResultIndex()).toBe(-1);
  });

  it('handleInput resets focusedResultIndex to -1', () => {
    const { container } = renderWithI18n(() => <SearchBar />);
    setFocusedResultIndex(1);
    flush();
    const input = container.querySelector('input')!;
    fireEvent.input(input, { target: { value: 'hello' } });
    flush();
    expect(focusedResultIndex()).toBe(-1);
  });

  it('handleClear resets totalMatches and focusedResultIndex', () => {
    const { container } = renderWithI18n(() => <SearchBar />);
    setSearchQuery('alpha');
    setTotalMatches(5);
    setFocusedResultIndex(2);
    flush();
    const clearButton = container.querySelector('button')!;
    fireEvent.click(clearButton);
    flush();
    expect(totalMatches()).toBe(0);
    expect(focusedResultIndex()).toBe(-1);
  });

  it('query shorter than the minimum length does not trigger a search', async () => {
    renderWithI18n(() => <SearchBar />);
    await advance();

    setSearchQuery('ab');
    await advance(500);

    expect(harness.deferreds).toHaveLength(0);
    expect(searchResults()).toEqual([]);
  });

  it('a 2-character CJK query triggers a search (CJK minimum is 1 character)', async () => {
    renderWithI18n(() => <SearchBar />);
    await advance();

    setSearchQuery('你好');
    await advance(500);

    expect(harness.deferreds).toHaveLength(1);
  });
});
