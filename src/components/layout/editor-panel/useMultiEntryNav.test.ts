const sessionControl = vi.hoisted(() => ({ current: '91' as string | null }));

vi.mock('../../../state/editorSession', async () => {
  const actual = await vi.importActual<typeof import('../../../state/editorSession')>(
    '../../../state/editorSession',
  );
  return {
    ...actual,
    captureEditorSession: () => {
      if (!sessionControl.current) throw new Error('Editor session unavailable');
      return sessionControl.current;
    },
    editorSession: () => sessionControl.current,
  };
});
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { createSignal, untrack } from 'solid-js';
import type { Editor } from '@tiptap/core';
import { computeIsEmpty } from './useEditorEmptyCheck';
import type { DiaryEntry, EntryMetadata } from '../../../lib/tauri';
import type { EntryLifecycleHook } from './useEntryLifecycle';
import type { EditorEmptyCheckHook } from './useEditorEmptyCheck';
import type { T as I18nT } from '../../../i18n';
import { abortEditorDrain, drainEditor, editorDraining } from '../../../state/editorSession';
import { executeCleanupCallbacks, registerCleanupCallback } from '../../../state/entries';
import { useEntryPersistence } from './useEntryPersistence';

// ---------------------------------------------------------------------------
// navigateToEntry / addEntry / handleDeleteEntry — real hook, mocked backend
// (TODO-0104: canLeaveCurrentEntry wiring, Tasks 4.1/4.2; PR #421 contention)
// ---------------------------------------------------------------------------

const mocks = vi.hoisted(() => ({
  createEntry: vi.fn(),
  deleteEntry: vi.fn(),
  deleteEntryIfEmpty: vi.fn(),
  saveEntry: vi.fn(),
  getEntriesForDate: vi.fn(),
  getAllEntryDates: vi.fn(),
  listEntryAttachments: vi.fn(() => Promise.resolve([] as unknown[])),
  confirmInApp: vi.fn(),
}));

vi.mock('../../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri');
  return {
    ...actual,
    createEntry: mocks.createEntry,
    deleteEntry: mocks.deleteEntry,
    deleteEntryIfEmpty: mocks.deleteEntryIfEmpty,
    saveEntry: mocks.saveEntry,
    getEntriesForDate: mocks.getEntriesForDate,
    getAllEntryDates: mocks.getAllEntryDates,
    listEntryAttachments: mocks.listEntryAttachments,
  };
});

vi.mock('../../../state/confirm-dialog', async () => {
  const actual = await vi.importActual<typeof import('../../../state/confirm-dialog')>(
    '../../../state/confirm-dialog',
  );
  return { ...actual, confirmInApp: mocks.confirmInApp };
});

import { useMultiEntryNav } from './useMultiEntryNav';

const fakeT: I18nT = (key) => key;

const fakeEmptyCheck: EditorEmptyCheckHook = {
  editorIsEmpty: () => false,
  setEditorIsEmpty: () => false,
  isContentEmpty: () => false,
};

function makeEntry(overrides: Partial<DiaryEntry> = {}): DiaryEntry {
  return {
    id: 1,
    date: '2026-01-01',
    title: 'Title',
    text: '<p>Text</p>',
    word_count: 1,
    date_created: '2026-01-01T00:00:00Z',
    date_updated: '2026-01-01T00:00:00Z',
    metadata: null,
    locked: false,
    ...overrides,
  };
}

interface MakeNavOptions {
  selectedDate?: () => string;
  isDisposed?: () => boolean;
  isLoadInFlight?: () => boolean;
  initialPendingEntryId?: number | null;
  onSetHydratedEntryId?: (id: number | null) => void;
}

/**
 * Builds a real `useMultiEntryNav` instance with a hand-built fake `lifecycle` — the
 * hook only calls a handful of `EntryLifecycleHook` methods, so a fake is more direct
 * here than instantiating the real `useEntryLifecycle`.
 */
function makeNav(
  initialEntries: DiaryEntry[],
  canLeaveCurrentEntry: () => Promise<boolean>,
  loadGeneration = () => 0,
  options: MakeNavOptions = {},
) {
  const [dayEntries, setDayEntries] = createSignal<DiaryEntry[]>(initialEntries);
  const [currentIndex, setCurrentIndex] = createSignal(0);
  const [pendingEntryId, setPendingEntryId] = createSignal<number | null>(
    options.initialPendingEntryId !== undefined
      ? options.initialPendingEntryId
      : (initialEntries[0]?.id ?? null),
  );
  const [isCreatingEntry, setIsCreatingEntry] = createSignal(false);
  const [_title, setTitle] = createSignal('');
  const [_content, setContent] = createSignal('');
  const [_wordCount, setWordCount] = createSignal(0);
  const [_entryMetadata, setEntryMetadata] = createSignal<EntryMetadata | null>(null);
  const [hydratedEntryId, setHydratedSignal] = createSignal<number | null>(
    options.initialPendingEntryId !== undefined
      ? options.initialPendingEntryId
      : (initialEntries[0]?.id ?? null),
  );
  const setHydratedEntryId = vi.fn((id: number | null) => {
    setHydratedSignal(id);
    options.onSetHydratedEntryId?.(id);
  });

  const flushCurrent = vi.fn(async () => {});
  const flushPendingCreation = vi.fn(async () => {});

  const lifecycle: EntryLifecycleHook = {
    loadEntriesForDate: vi.fn(async () => {}),
    startEntryCreation: vi.fn(),
    flushPendingCreation,
    flushCurrent,
    discardAndReload: vi.fn(async () => {}),
    canLeaveCurrentEntry: vi.fn(canLeaveCurrentEntry),
    debouncedSave: Object.assign(vi.fn(), { cancel: vi.fn() }),
    entryCommitTargets: {
      setCurrentIndex,
      setPendingEntryId,
      setTitle,
      setContent,
      setWordCount,
      setEntryMetadata,
      setHydratedEntryId,
      bumpDocumentGeneration: vi.fn(),
    },
    loadGeneration,
    isLoadInFlight: options.isLoadInFlight ?? (() => false),
    isDisposed: options.isDisposed ?? (() => false),
    dispose: vi.fn(),
  };

  const nav = useMultiEntryNav({
    t: fakeT,
    selectedDate: options.selectedDate ?? (() => '2026-01-01'),
    dayEntries,
    setDayEntries,
    currentIndex,
    pendingEntryId,
    isCreatingEntry,
    setIsCreatingEntry,
    emptyCheck: fakeEmptyCheck,
    lifecycle,
  });

  return {
    nav,
    dayEntries,
    setDayEntries,
    currentIndex,
    pendingEntryId,
    setPendingEntryId,
    hydratedEntryId,
    setHydratedEntryId,
    flushCurrent,
    lifecycle,
  };
}

function deferred<T = void>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function resetMocks() {
  sessionControl.current = '91';
  abortEditorDrain();
  mocks.createEntry.mockReset();
  mocks.deleteEntry.mockReset().mockResolvedValue(undefined);
  mocks.deleteEntryIfEmpty.mockReset().mockResolvedValue(true);
  mocks.saveEntry.mockReset().mockResolvedValue('Saved');
  mocks.getEntriesForDate.mockReset();
  mocks.getAllEntryDates.mockReset().mockResolvedValue([]);
  mocks.listEntryAttachments.mockReset().mockResolvedValue([]);
  mocks.confirmInApp.mockReset();
}

describe('navigateToEntry — canLeaveCurrentEntry gate (TODO-0104)', () => {
  beforeEach(resetMocks);

  it('aborts without changing dayEntries or currentIndex when the guard denies navigation', async () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    const { nav, dayEntries, currentIndex, flushCurrent } = makeNav(entries, async () => false);

    await nav.navigateToEntry(1);

    expect(dayEntries()).toEqual(entries);
    expect(currentIndex()).toBe(0);
    expect(flushCurrent).not.toHaveBeenCalled();
    expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
  });

  it('proceeds normally when the guard approves', async () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    mocks.getEntriesForDate.mockResolvedValue(entries.slice().reverse());
    const { nav, currentIndex, flushCurrent } = makeNav(entries, async () => true);

    await nav.navigateToEntry(1);

    expect(flushCurrent).not.toHaveBeenCalled(); // the guard owns the flush
    expect(currentIndex()).toBe(1);
  });

  it('lands on the id-correct entry when the guard deleted the entry before the target', async () => {
    // Old list: A(1), B(2, current — about to be confirmed-deleted), C(3), D(4).
    // User clicks "next" from B → newIndex=2 (targets C). Backend truth after B's
    // deletion no longer includes it — the fix must land on C, not D.
    const entries = [
      makeEntry({ id: 1, title: 'A' }),
      makeEntry({ id: 2, title: 'B' }),
      makeEntry({ id: 3, title: 'C' }),
      makeEntry({ id: 4, title: 'D' }),
    ];
    // fetchEntriesOrdered reverses the backend's newest-first order — feed already
    // oldest-first here so the reversal inside fetchEntriesOrdered lands back on `entries`.
    mocks.getEntriesForDate.mockResolvedValue(
      [entries[0], entries[2], entries[3]].slice().reverse(),
    );
    const { nav, currentIndex } = makeNav(entries, async () => true);

    await nav.navigateToEntry(2);

    expect(currentIndex()).toBe(1); // C's new position after B's removal
  });
});

describe('addEntry — canLeaveCurrentEntry gate (TODO-0104)', () => {
  beforeEach(resetMocks);

  it('discards a delayed Add after a date reload even when the same day is selected again', async () => {
    let generation = 1;
    const { nav, pendingEntryId } = makeNav(
      [makeEntry()],
      async () => true,
      () => generation,
    );
    mocks.createEntry.mockImplementationOnce(async () => {
      generation++;
      return makeEntry({ id: 2 });
    });
    mocks.getAllEntryDates.mockResolvedValue([]);
    await nav.addEntry();
    expect(mocks.createEntry).toHaveBeenCalledOnce();
    expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', '');
    expect(pendingEntryId()).toBe(1);
  });

  it('coalesces add requests made before reactive state settles', async () => {
    let resolveGuard!: (allowed: boolean) => void;
    const guard = vi.fn(
      () =>
        new Promise<boolean>((resolve) => {
          resolveGuard = resolve;
        }),
    );
    const { nav } = makeNav([makeEntry()], guard);
    const first = nav.addEntry();
    const second = nav.addEntry();
    expect(guard).toHaveBeenCalledTimes(1);
    resolveGuard(false);
    await Promise.all([first, second]);
    expect(mocks.createEntry).not.toHaveBeenCalled();
  });

  it("still creates a new entry when the guard approves (the common case — the existing isContentEmpty gate keeps the guard's delete branch unreachable here)", async () => {
    const existing = makeEntry({ id: 1 });
    const created = makeEntry({ id: 2, title: '', text: '' });
    mocks.createEntry.mockResolvedValue(created);
    mocks.getEntriesForDate.mockResolvedValue([created, existing]);
    mocks.getAllEntryDates.mockResolvedValue(['2026-01-01']);
    const { nav, dayEntries } = makeNav([existing], async () => true);

    await nav.addEntry();

    expect(mocks.createEntry).toHaveBeenCalledWith('91', '2026-01-01');
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
    expect(dayEntries().some((e) => e.id === 2)).toBe(true);
  });
});

describe('handleDeleteEntry — lock/close contention and mandatory lock bypass', () => {
  beforeEach(resetMocks);

  it('holds drainEditor across confirmed deletion so concurrent lock/close drain is rejected', async () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2, title: 'Second' })];
    const deleteGate = deferred<void>();
    mocks.confirmInApp.mockResolvedValueOnce(true);
    mocks.deleteEntry.mockImplementationOnce(() => deleteGate.promise);
    mocks.getEntriesForDate.mockResolvedValueOnce([entries[1]]);

    const { nav, pendingEntryId, dayEntries } = makeNav(entries, async () => true);
    const deleting = nav.handleDeleteEntry();

    await vi.waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 1));
    expect(editorDraining()).toBe(true);
    await expect(drainEditor(async () => true)).rejects.toThrow('already in progress');

    deleteGate.resolve();
    await deleting;

    expect(editorDraining()).toBe(false);
    expect(pendingEntryId()).toBe(2);
    expect(dayEntries().map((e) => e.id)).toEqual([2]);
  });

  it('aborts confirmed deletion without disarming hydration when drainEditor is already held', async () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    const outerGate = deferred<void>();
    mocks.confirmInApp.mockResolvedValueOnce(true);

    const { nav, pendingEntryId, hydratedEntryId } = makeNav(entries, async () => true);
    const outerDrain = drainEditor(() => outerGate.promise);

    await nav.handleDeleteEntry();

    expect(mocks.deleteEntry).not.toHaveBeenCalled();
    expect(pendingEntryId()).toBe(1);
    expect(hydratedEntryId()).toBe(1);

    outerGate.resolve();
    await outerDrain;
  });

  it.each([true, false])(
    'waits for delete before mandatory cleanup (deleted=%s)',
    async (deleted) => {
      const entries = [makeEntry({ id: 1, title: 'Original' }), makeEntry({ id: 2 })];
      const [dayEntries, setDayEntries] = createSignal<DiaryEntry[]>(entries);
      const [currentIndex, setCurrentIndex] = createSignal(0);
      const [pendingEntryId, setPendingEntryId] = createSignal<number | null>(1);
      const [isCreatingEntry, setIsCreatingEntry] = createSignal(false);
      const [title, setTitle] = createSignal('Dirty edit');
      const [content, setContent] = createSignal('<p>Dirty body</p>');
      const [_wordCount, setWordCount] = createSignal(2);
      const [entryMetadata, setEntryMetadata] = createSignal<EntryMetadata | null>(null);

      const persistence = useEntryPersistence({
        editorInstance: () => null,
        title,
        content,
        pendingEntryId,
        entryMetadata,
        dayEntries,
        setDayEntries,
        onEmptyEntryDeleted: async () => {},
      });
      persistence.setHydratedEntryId(1);
      // Mark entry 1 dirty via debouncedSave, as user typing does.
      persistence.debouncedSave(1, 'Dirty edit', '<p>Dirty body</p>', false, null);
      expect(persistence.dirty()).toBe(true);

      // Mirror useEntryLifecycle's registered lock/close cleanup callback.
      const unregisterLifecycleCleanup = registerCleanupCallback(async () => {
        await persistence.flushCurrent('lockCleanup');
        if (persistence.dirty()) throw new Error('Save not confirmed');
      });

      const lifecycle: EntryLifecycleHook = {
        loadEntriesForDate: vi.fn(async () => {}),
        startEntryCreation: vi.fn(),
        flushPendingCreation: vi.fn(async () => {}),
        flushCurrent: persistence.flushCurrent,
        discardAndReload: vi.fn(async () => {}),
        canLeaveCurrentEntry: vi.fn(async () => true),
        debouncedSave: persistence.debouncedSave,
        entryCommitTargets: {
          setCurrentIndex,
          setPendingEntryId,
          setTitle,
          setContent,
          setWordCount,
          setEntryMetadata,
          setHydratedEntryId: persistence.setHydratedEntryId,
          bumpDocumentGeneration: vi.fn(),
        },
        loadGeneration: () => 0,
        isLoadInFlight: () => false,
        isDisposed: persistence.isDisposed,
        dispose: persistence.markDisposed,
      };

      const nav = useMultiEntryNav({
        t: fakeT,
        selectedDate: () => '2026-01-01',
        dayEntries,
        setDayEntries,
        currentIndex,
        pendingEntryId,
        isCreatingEntry,
        setIsCreatingEntry,
        emptyCheck: fakeEmptyCheck,
        lifecycle,
      });

      const deleteGate = deferred<void>();
      mocks.confirmInApp.mockResolvedValueOnce(true);
      mocks.deleteEntry.mockImplementationOnce(() => deleteGate.promise);

      try {
        const deleting = nav.handleDeleteEntry();
        await vi.waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 1));

        expect(persistence.getHydratedEntryId()).toBe(1);
        expect(persistence.dirty()).toBe(true);

        // Simulate mandatory unattended lock bypassing drainEditor and running cleanup callbacks.
        let cleanupFinished = false;
        const cleanup = executeCleanupCallbacks().then(() => {
          cleanupFinished = true;
        });
        await Promise.resolve();
        await Promise.resolve();

        // Cleanup waits for the confirmed delete to settle and never queues saveEntry.
        expect(cleanupFinished).toBe(false);
        expect(mocks.saveEntry).not.toHaveBeenCalled();

        if (deleted) deleteGate.resolve();
        else deleteGate.reject(new Error('delete failed'));
        await Promise.all([deleting, cleanup]);
        if (!deleted) {
          expect(mocks.saveEntry).toHaveBeenCalledWith(
            '91',
            1,
            'Dirty edit',
            '<p>Dirty body</p>',
            null,
          );
          expect(untrack(pendingEntryId)).toBe(1);
          return;
        }

        expect(cleanupFinished).toBe(true);
        expect(mocks.saveEntry).not.toHaveBeenCalled();
        expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
        expect(untrack(pendingEntryId)).toBeNull();
      } finally {
        unregisterLifecycleCleanup();
        persistence.markDisposed();
      }
    },
  );

  it('restores hydration if deleteEntry fails while the editor still owns the entry', async () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    mocks.confirmInApp.mockResolvedValueOnce(true);
    mocks.deleteEntry.mockRejectedValueOnce(new Error('SQLITE_BUSY'));

    const { nav, pendingEntryId, hydratedEntryId, setHydratedEntryId } = makeNav(
      entries,
      async () => true,
    );
    await nav.handleDeleteEntry();

    expect(setHydratedEntryId).not.toHaveBeenCalled();
    expect(hydratedEntryId()).toBe(1);
    expect(pendingEntryId()).toBe(1);
  });

  it('preserves stale navigation guards when date changes during confirm or delete', async () => {
    let currentDate = '2026-01-01';
    let generation = 0;
    const confirmGate = deferred<boolean>();
    mocks.confirmInApp.mockImplementationOnce(() => confirmGate.promise);

    const { nav, pendingEntryId } = makeNav(
      [makeEntry({ id: 1 }), makeEntry({ id: 2 })],
      async () => true,
      () => generation,
      { selectedDate: () => currentDate },
    );

    const firstDelete = nav.handleDeleteEntry();
    currentDate = '2026-01-02';
    generation++;
    confirmGate.resolve(true);
    await firstDelete;

    expect(mocks.deleteEntry).not.toHaveBeenCalled();
    expect(pendingEntryId()).toBe(1);

    // Date change during in-flight delete must not clobber the new date's editor state.
    const deleteGate = deferred<void>();
    mocks.confirmInApp.mockResolvedValueOnce(true);
    mocks.deleteEntry.mockImplementationOnce(() => deleteGate.promise);
    const secondDelete = nav.handleDeleteEntry();
    await vi.waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 1));

    currentDate = '2026-01-03';
    generation++;
    deleteGate.resolve();
    await secondDelete;

    expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
    expect(pendingEntryId()).toBe(1);
  });
});

describe('addEntry — drainEditor contention and stale orphan cleanup', () => {
  beforeEach(resetMocks);

  it('aborts before createEntry when drainEditor is already held', async () => {
    const outerGate = deferred<void>();
    const outerDrain = drainEditor(() => outerGate.promise);
    const { nav } = makeNav([makeEntry({ id: 1 })], async () => true);

    await nav.addEntry();

    expect(mocks.createEntry).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();

    outerGate.resolve();
    await outerDrain;
  });

  it('holds drainEditor across createEntry and commit so concurrent close/lock drain is rejected', async () => {
    const existing = makeEntry({ id: 1 });
    const created = makeEntry({ id: 2, title: '', text: '' });
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);
    mocks.getEntriesForDate.mockResolvedValueOnce([created, existing]);

    const { nav, pendingEntryId } = makeNav([existing], async () => true);
    const adding = nav.addEntry();

    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());
    expect(editorDraining()).toBe(true);
    await expect(drainEditor(async () => true)).rejects.toThrow('already in progress');

    createGate.resolve(created);
    await adding;

    expect(editorDraining()).toBe(false);
    expect(pendingEntryId()).toBe(2);
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('deletes the orphan blank row when date changes while createEntry is in flight', async () => {
    let currentDate = '2026-01-01';
    let generation = 1;
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const { nav, pendingEntryId } = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => generation,
      { selectedDate: () => currentDate },
    );

    const adding = nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledWith('91', '2026-01-01'));

    currentDate = '2026-01-02';
    generation++;
    createGate.resolve(makeEntry({ id: 2, date: '2026-01-01', title: '', text: '' }));
    await adding;

    expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', '');
    expect(pendingEntryId()).toBe(1);
  });

  it('deletes the orphan blank row when date changes while fetchEntriesOrdered is in flight', async () => {
    let currentDate = '2026-01-01';
    const created = makeEntry({ id: 2, date: '2026-01-01', title: '', text: '' });
    const fetchGate = deferred<DiaryEntry[]>();
    mocks.createEntry.mockResolvedValueOnce(created);
    mocks.getEntriesForDate.mockImplementationOnce(() => fetchGate.promise);

    const { nav, pendingEntryId } = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => 0,
      {
        selectedDate: () => currentDate,
      },
    );

    const adding = nav.addEntry();
    await vi.waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledOnce());

    currentDate = '2026-01-02';
    fetchGate.resolve([created, makeEntry({ id: 1 })]);
    await adding;

    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', '');
    expect(pendingEntryId()).toBe(1);
  });

  it('deletes the orphan blank row when the editor disposes during createEntry with no replacement', async () => {
    let disposed = false;
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const { nav } = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => 0,
      {
        isDisposed: () => disposed,
      },
    );

    const adding = nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    disposed = true;
    createGate.resolve(makeEntry({ id: 2, title: '', text: '' }));
    await adding;

    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', '');
  });

  it('aborts in-flight Add and cleans up the orphan blank row before lock/close cleanup resolves', async () => {
    const createGate = deferred<DiaryEntry>();
    const deleteGate = deferred<boolean>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);
    mocks.deleteEntryIfEmpty.mockImplementationOnce(() => deleteGate.promise);

    const { nav, pendingEntryId } = makeNav([makeEntry({ id: 1 })], async () => true);
    const adding = nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    let cleanupFinished = false;
    const cleanup = executeCleanupCallbacks().then(() => {
      cleanupFinished = true;
    });
    await Promise.resolve();
    expect(cleanupFinished).toBe(false);

    createGate.resolve(makeEntry({ id: 2, title: '', text: '' }));
    await vi.waitFor(() => expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', ''));
    expect(cleanupFinished).toBe(false);

    deleteGate.resolve(true);
    await Promise.all([adding, cleanup]);

    expect(cleanupFinished).toBe(true);
    expect(mocks.getEntriesForDate).not.toHaveBeenCalled();
    expect(pendingEntryId()).toBe(1);
  });

  it('does NOT delete the row if another mounted editor adopted it after the first editor disposed', async () => {
    let disposed1 = false;
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const editor1 = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => 0,
      {
        isDisposed: () => disposed1,
      },
    );

    const adding = editor1.nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    disposed1 = true;
    const adopted = makeEntry({ id: 2, title: '', text: '' });
    makeNav(
      [makeEntry({ id: 1 }), adopted],
      async () => true,
      () => 0,
      {
        initialPendingEntryId: 2,
      },
    );

    createGate.resolve(adopted);
    await adding;

    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('does NOT delete the row if a replacement editor is actively loading the same date', async () => {
    let disposed1 = false;
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const editor1 = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => 0,
      {
        isDisposed: () => disposed1,
      },
    );

    const adding = editor1.nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    disposed1 = true;
    makeNav(
      [],
      async () => true,
      () => 0,
      {
        selectedDate: () => '2026-01-01',
        isLoadInFlight: () => true,
        initialPendingEntryId: null,
      },
    );

    createGate.resolve(makeEntry({ id: 2, title: '', text: '' }));
    await adding;

    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('deletes the orphan row when a replacement editor mounted on a different date', async () => {
    let disposed1 = false;
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const editor1 = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => 0,
      {
        isDisposed: () => disposed1,
      },
    );

    const adding = editor1.nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    disposed1 = true;
    makeNav(
      [],
      async () => true,
      () => 0,
      {
        selectedDate: () => '2026-01-02',
        isLoadInFlight: () => true,
        initialPendingEntryId: null,
      },
    );

    createGate.resolve(makeEntry({ id: 2, date: '2026-01-01', title: '', text: '' }));
    await adding;

    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 2, '', '');
  });

  it('does NOT delete the row if a same-day reload in the same editor adopted it', async () => {
    let generation = 1;
    const created = makeEntry({ id: 2, title: '', text: '' });
    const createGate = deferred<DiaryEntry>();
    mocks.createEntry.mockImplementationOnce(() => createGate.promise);

    const { nav, setDayEntries, setPendingEntryId } = makeNav(
      [makeEntry({ id: 1 })],
      async () => true,
      () => generation,
    );

    const adding = nav.addEntry();
    await vi.waitFor(() => expect(mocks.createEntry).toHaveBeenCalledOnce());

    generation++;
    setDayEntries([makeEntry({ id: 1 }), created]);
    setPendingEntryId(2);
    createGate.resolve(created);
    await adding;

    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });
});

/**
 * Tests for the per-day navigation logic owned by the useMultiEntryNav hook.
 *
 * TipTap cannot run in jsdom, so these tests validate the logic as pure
 * functions using the shared `computeIsEmpty` helper plus local mirrors of
 * the addDisabled / post-delete index calculations exactly as they appear in
 * the hook and the shell JSX.
 */

interface MockEditorShape {
  isEmpty: boolean;
  isDestroyed: boolean;
  getText: () => string;
}

function makeEditor(mock: MockEditorShape): Editor {
  return {
    isEmpty: mock.isEmpty,
    isDestroyed: mock.isDestroyed,
    getText: mock.getText,
    state: { doc: { descendants: () => {} } },
  } as unknown as Editor;
}

/**
 * Mirrors the addDisabled prop computation in EditorPanel's JSX:
 *   isCreatingEntry() || pendingEntryId() === null || isContentEmpty()
 */
function computeAddDisabled(params: {
  isCreatingEntry: boolean;
  pendingEntryId: number | null;
  editor: Editor | null;
  currentContent: string;
}): boolean {
  return (
    params.isCreatingEntry ||
    params.pendingEntryId === null ||
    computeIsEmpty(params.editor, params.currentContent)
  );
}

// ---------------------------------------------------------------------------
// Bug regression: "+" stuck disabled after navigating from blank entry
// ---------------------------------------------------------------------------

describe('Bug regression: "+" stuck disabled after navigating from blank entry', () => {
  it('[before fix] addDisabled is true when editor.isEmpty is stale from blank entry', () => {
    // Simulates setPendingEntryId(1) triggering re-evaluation:
    //   - editor.isEmpty is still true (TipTap hasn't processed entry1.text yet)
    //   - pendingEntryId just changed from null → 1
    const staleEditor = makeEditor({ isEmpty: true, isDestroyed: false, getText: () => '' });
    const addDisabled = computeAddDisabled({
      isCreatingEntry: false,
      pendingEntryId: 1,
      editor: staleEditor,
      currentContent: '<p></p>',
    });
    expect(addDisabled).toBe(true); // WRONG — but this is the stuck state before the fix
  });

  it('[after fix] addDisabled becomes false once TipTap processes the entry content', () => {
    const updatedEditor = makeEditor({
      isEmpty: false,
      isDestroyed: false,
      getText: () => 'Hello world',
    });
    const addDisabled = computeAddDisabled({
      isCreatingEntry: false,
      pendingEntryId: 1,
      editor: updatedEditor,
      currentContent: '<p>Hello world</p>',
    });
    expect(addDisabled).toBe(false); // Correct — "+" button is enabled
  });

  it('computeIsEmpty transitions from true to false when onUpdate fires with real content', () => {
    const blankEditor = makeEditor({ isEmpty: true, isDestroyed: false, getText: () => '' });
    const loadedEditor = makeEditor({
      isEmpty: false,
      isDestroyed: false,
      getText: () => 'Hello world',
    });

    const beforeOnUpdate = computeIsEmpty(blankEditor, '<p></p>');
    const afterOnUpdate = computeIsEmpty(loadedEditor, '<p>Hello world</p>');

    expect(beforeOnUpdate).toBe(true);
    expect(afterOnUpdate).toBe(false);
    expect(beforeOnUpdate).not.toBe(afterOnUpdate);
  });
});

// ---------------------------------------------------------------------------
// addDisabled formula correctness
// ---------------------------------------------------------------------------

describe('addDisabled formula — correct behavior after fix', () => {
  const nonEmptyEditor = makeEditor({
    isEmpty: false,
    isDestroyed: false,
    getText: () => 'Hello world',
  });
  const emptyEditor = makeEditor({ isEmpty: true, isDestroyed: false, getText: () => '' });

  it('is false when entry exists, has content, and is not creating', () => {
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId: 1,
        editor: nonEmptyEditor,
        currentContent: '<p>Hello world</p>',
      }),
    ).toBe(false);
  });

  it('is true when isCreatingEntry is set (prevents double-create)', () => {
    expect(
      computeAddDisabled({
        isCreatingEntry: true,
        pendingEntryId: 1,
        editor: nonEmptyEditor,
        currentContent: '<p>Hello world</p>',
      }),
    ).toBe(true);
  });

  it('is true when pendingEntryId is null (no entry yet — first keystroke will create one)', () => {
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId: null,
        editor: nonEmptyEditor,
        currentContent: '<p>Hello world</p>',
      }),
    ).toBe(true);
  });

  it('is true when editor is empty (blank new entry — must write something first)', () => {
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId: 2,
        editor: emptyEditor,
        currentContent: '<p></p>',
      }),
    ).toBe(true);
  });

  it('is false immediately after navigating to an entry with content (post-fix state)', () => {
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId: 1,
        editor: nonEmptyEditor,
        currentContent: '<p>Hello world</p>',
      }),
    ).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// Post-delete auto-navigation — Bug 2: day-switch leaves "+" blocked
// ---------------------------------------------------------------------------

type MockEntry = { id: number; title: string; text: string };

/**
 * Mirrors saveCurrentById's post-delete navigation. When entries remain: clamp
 * to nearest. When none remain: reset to blank state.
 */
function computePostDeleteState(
  dayEntries: MockEntry[],
  deletedId: number,
  currentIndex: number,
): { pendingEntryId: number | null; currentIndex: number; navigated: boolean } {
  const updatedEntries = dayEntries.filter((e) => e.id !== deletedId);
  if (updatedEntries.length > 0) {
    const newIdx = Math.min(currentIndex, updatedEntries.length - 1);
    return { pendingEntryId: updatedEntries[newIdx].id, currentIndex: newIdx, navigated: true };
  }
  return { pendingEntryId: null, currentIndex: 0, navigated: false };
}

describe('Post-delete auto-navigation — Bug 2: day-switch leaves "+" blocked', () => {
  const entry1: MockEntry = { id: 1, title: 'Entry 1', text: '<p>Hello world</p>' };
  const blankEntry: MockEntry = { id: 2, title: '', text: '' };

  it('[before fix] pendingEntryId would be null even though a real entry remains', () => {
    const pendingEntryId = null;
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId,
        editor: null,
        currentContent: '',
      }),
    ).toBe(true); // WRONG — entry1 exists and has content
  });

  it('[after fix] navigates to remaining entry instead of resetting to null', () => {
    const result = computePostDeleteState([entry1, blankEntry], blankEntry.id, 1);
    expect(result.pendingEntryId).toBe(entry1.id);
    expect(result.navigated).toBe(true);
  });

  it('clamps index to last valid entry after deletion', () => {
    const result = computePostDeleteState([entry1, blankEntry], blankEntry.id, 1);
    expect(result.currentIndex).toBe(0);
  });

  it('keeps current index when deletion does not require clamping', () => {
    const e0: MockEntry = { id: 10, title: '', text: '<p>A</p>' };
    const e1: MockEntry = { id: 11, title: '', text: '<p>B</p>' };
    const blank: MockEntry = { id: 12, title: '', text: '' };
    const result = computePostDeleteState([e0, e1, blank], blank.id, 1);
    expect(result.currentIndex).toBe(1);
    expect(result.pendingEntryId).toBe(e1.id);
  });

  it('sets pendingEntryId to null when no entries remain', () => {
    const result = computePostDeleteState([blankEntry], blankEntry.id, 0);
    expect(result.pendingEntryId).toBeNull();
    expect(result.navigated).toBe(false);
    expect(result.currentIndex).toBe(0);
  });

  it('[after fix] addDisabled is false once auto-navigation loads entry1 and TipTap updates', () => {
    const loadedEditor = makeEditor({
      isEmpty: false,
      isDestroyed: false,
      getText: () => 'Hello world',
    });
    expect(
      computeAddDisabled({
        isCreatingEntry: false,
        pendingEntryId: entry1.id,
        editor: loadedEditor,
        currentContent: entry1.text,
      }),
    ).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// handleDeleteEntry — post-delete index / entry selection
// ---------------------------------------------------------------------------

/** Mirrors handleDeleteEntry's post-delete navigation logic. */
function calculatePostDeleteIndex(
  currentIndex: number,
  entriesAfterDelete: { id: number }[],
): { newIndex: number; entryId: number | null } {
  if (entriesAfterDelete.length === 0) {
    return { newIndex: 0, entryId: null };
  }
  let newIndex = currentIndex;
  if (newIndex >= entriesAfterDelete.length) {
    newIndex = entriesAfterDelete.length - 1;
  }
  const entry = entriesAfterDelete[newIndex];
  return { newIndex, entryId: entry.id };
}

describe('handleDeleteEntry — middle entry', () => {
  it('stays at same index when deleting middle entry', () => {
    const afterDelete = [{ id: 1 }, { id: 3 }];
    const result = calculatePostDeleteIndex(1, afterDelete);
    expect(result.newIndex).toBe(1);
    expect(result.entryId).toBe(3);
  });
});

describe('handleDeleteEntry — last entry', () => {
  it('navigates to new last entry when deleting last entry', () => {
    const afterDelete = [{ id: 1 }];
    const result = calculatePostDeleteIndex(1, afterDelete);
    expect(result.newIndex).toBe(0);
    expect(result.entryId).toBe(1);
  });

  it('clamps index to last position when deleting last of many', () => {
    const afterDelete = [{ id: 1 }, { id: 2 }, { id: 3 }];
    const result = calculatePostDeleteIndex(3, afterDelete);
    expect(result.newIndex).toBe(2);
    expect(result.entryId).toBe(3);
  });
});

describe('handleDeleteEntry — first entry', () => {
  it('stays at index 0 when deleting first entry', () => {
    const afterDelete = [{ id: 2 }];
    const result = calculatePostDeleteIndex(0, afterDelete);
    expect(result.newIndex).toBe(0);
    expect(result.entryId).toBe(2);
  });
});

describe('handleDeleteEntry — only entry', () => {
  it('resets to empty state when deleting only entry', () => {
    const afterDelete: { id: number }[] = [];
    const result = calculatePostDeleteIndex(0, afterDelete);
    expect(result.newIndex).toBe(0);
    expect(result.entryId).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// Guard clauses — prevent delete when conditions not met
// ---------------------------------------------------------------------------

describe('handleDeleteEntry — guard clauses', () => {
  it('prevents delete when day has only 1 entry', () => {
    const dayEntries = [{ id: 1 }];
    const shouldAllowDelete = dayEntries.length > 1;
    expect(shouldAllowDelete).toBe(false);
  });

  it('allows delete when day has multiple entries', () => {
    const dayEntries = [{ id: 1 }, { id: 2 }];
    const shouldAllowDelete = dayEntries.length > 1;
    expect(shouldAllowDelete).toBe(true);
  });

  it('requires entry to have id for deletion', () => {
    const entryToDelete: { id?: number } = { id: undefined };
    const hasValidId = entryToDelete?.id !== undefined;
    expect(hasValidId).toBe(false);
  });

  it('proceeds with delete when entry has valid id', () => {
    const entryToDelete = { id: 5 };
    const hasValidId = entryToDelete?.id !== undefined;
    expect(hasValidId).toBe(true);
  });
});

// ---------------------------------------------------------------------------
// Delete button — disabled state in EntryNavBar
// ---------------------------------------------------------------------------

describe('delete button — disabled state', () => {
  it('disables delete button when isCreatingEntry is true', () => {
    const isCreatingEntry = true;
    const dayEntries = [{ id: 1 }, { id: 2 }];
    const isDisabled = isCreatingEntry || dayEntries.length <= 1;
    expect(isDisabled).toBe(true);
  });

  it('disables delete button when only 1 entry exists', () => {
    const isCreatingEntry = false;
    const dayEntries = [{ id: 1 }];
    const isDisabled = isCreatingEntry || dayEntries.length <= 1;
    expect(isDisabled).toBe(true);
  });

  it('enables delete button when creating is done and multiple entries exist', () => {
    const isCreatingEntry = false;
    const dayEntries = [{ id: 1 }, { id: 2 }];
    const isDisabled = isCreatingEntry || dayEntries.length <= 1;
    expect(isDisabled).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// Task 4.2: navToken race guard — only the last navigateToEntry wins
// ---------------------------------------------------------------------------

describe('navToken race guard — navigateToEntry (Task 4.2)', () => {
  it('a later navigation cancels an earlier one (token check)', () => {
    // Models the navToken pattern inside navigateToEntry:
    // - Each call increments navToken before awaiting.
    // - A check `token !== navToken` after the await short-circuits if a newer call ran.
    let navToken = 0;
    const results: string[] = [];

    function simulateNavigate(entryTitle: string): () => Promise<void> {
      const token = ++navToken;
      return async () => {
        // Simulate the async fetchEntriesOrdered await
        await Promise.resolve();
        if (token !== navToken) return; // stale — a newer call beat us
        results.push(entryTitle);
      };
    }

    const nav1 = simulateNavigate('Entry A');
    const nav2 = simulateNavigate('Entry B');

    // Run both; nav2 should win because it incremented navToken last.
    Promise.all([nav1(), nav2()]).then(() => {
      expect(results).toEqual(['Entry B']);
    });

    // Verify: token for nav1 (1) !== navToken (2) → nav1 is discarded.
    expect(navToken).toBe(2);
  });

  it('a single navigation completes when not cancelled', async () => {
    let navToken = 0;
    const results: string[] = [];

    async function simulateNavigate(entryTitle: string): Promise<void> {
      const token = ++navToken;
      await Promise.resolve();
      if (token !== navToken) return;
      results.push(entryTitle);
    }

    await simulateNavigate('Only Entry');
    expect(results).toEqual(['Only Entry']);
  });
});

describe('EntryNavBar — delete button visibility', () => {
  it('does NOT show delete button when total is 1', () => {
    const total = 1;
    const onDeleteProvided = true;
    const shouldShow = total > 1 && onDeleteProvided;
    expect(shouldShow).toBe(false);
  });

  it('does NOT show delete button when onDelete not provided', () => {
    const total = 3;
    const onDeleteProvided = false;
    const shouldShow = total > 1 && onDeleteProvided;
    expect(shouldShow).toBe(false);
  });

  it('shows delete button when total > 1 and onDelete provided', () => {
    const total = 3;
    const onDeleteProvided = true;
    const shouldShow = total > 1 && onDeleteProvided;
    expect(shouldShow).toBe(true);
  });
});
