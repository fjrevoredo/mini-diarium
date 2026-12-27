vi.mock('../../state/editorSession', () => ({
  captureEditorSession: () => '91',
  editorSession: () => '91',
  editorDraining: () => false,
  drainEditor: (run: () => Promise<boolean>) => run(),
}));
/* eslint-disable solid/reactivity -- intentional test shim, not a reactive component */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createEffect, onCleanup, onSettled } from 'solid-js';
import { screen, waitFor as waitForDom, fireEvent } from '@solidjs/testing-library';
import { executeCleanupCallbacks } from '../../state/entries';
import { renderWithI18n } from '../../test/i18n-test-utils';
import type { DiaryEntry } from '../../lib/tauri';

// Mock calls and input values can change without a DOM mutation. Poll those
// promptly while keeping Testing Library's timeout and mutation observer.
function waitFor<T>(check: () => T | Promise<T>, options?: Parameters<typeof waitForDom>[1]) {
  return waitForDom(check, { interval: 5, ...options });
}

/**
 * Integration tests for EditorPanel covering the four flows called out in the
 * M6 review: load-then-type, switch-day-while-unsaved, delete-empty-on-nav,
 * create-on-first-keystroke — plus the TODO-0089 body-wipe races.
 *
 * TipTap refuses to mount in jsdom, so `DiaryEditor` is replaced with a fake that
 * models the parts of the real lifecycle these tests depend on: `getHTML()` tracks
 * the document, `isEmpty` follows it, the `props.content` sync effect mirrors
 * DiaryEditor's own (setContent + onSetContent, never onUpdate), image nodes are
 * visible to `state.doc.descendants`, and `isDestroyed` flips in `onCleanup` — which
 * in dev builds runs BEFORE the parent's `lifecycle.dispose()`, so teardown tests
 * exercise the destroyed-editor fallback rather than a conveniently alive mock.
 * A shared `editorBus` lets tests synchronously drive callbacks the way TipTap would.
 */

// ── Shared editor bus + tauri mocks (hoisted so vi.mock sees them) ────────────

interface MockChain {
  focus: (position?: string) => MockChain;
  setHorizontalRule: () => MockChain;
  insertContent: (html: string) => MockChain;
  insertContentAt: (position: unknown, html: string) => MockChain;
  run: () => boolean;
}

const bus = vi.hoisted(() => {
  const state = {
    onUpdate: null as ((html: string) => void) | null,
    onSetContent: null as ((isEmpty: boolean) => void) | null,
    onImportMarkdown: null as (() => void) | null,
    onEntryMetadataChange: null as
      ((meta: import('../../lib/tauri').EntryMetadata | null) => void) | null,
    lastContent: '' as string,
    mockEditor: null as unknown as {
      isEmpty: boolean;
      isDestroyed: boolean;
      getHTML: () => string;
      getText: () => string;
      commands: {
        setContent: (html: string) => void;
        focus: () => void;
        scrollIntoView: () => void;
      };
      view: { focus: () => void; dispatch: () => void };
      chain: () => MockChain;
      state: {
        tr: { setSelection: () => null };
        doc: {
          content: { size: number };
          lastChild: null;
          descendants: (fn: (node: { type: { name: string } }) => void) => void;
        };
      };
    },
    /** Every command that a chain ran, with its arguments. */
    chainCalls: [] as [command: string, ...args: unknown[]][],
  };
  return state;
});

/** The mock document has no nodes, so its end position is a fixed number. */
const MOCK_DOC_SIZE = vi.hoisted(() => 77);

/** Mirrors TipTap's notion of an empty document for the HTML shells the editor emits. */
const isBlankHtml = vi.hoisted(
  () => (html: string) => !html || html === '<p></p>' || html === '<p><br></p>',
);

const mocks = vi.hoisted(() => ({
  createEntry: vi.fn(),
  saveEntry: vi.fn(),
  deleteEntry: vi.fn(),
  deleteEntryIfEmpty: vi.fn(),
  entryHasContent: vi.fn(),
  getEntriesForDate: vi.fn(),
  getAllEntryDates: vi.fn(),
  getEntryImages: vi.fn(),
  setEntryLocked: vi.fn(),
  getLockedEntryDates: vi.fn(),
  readTextFile: vi.fn(),
  confirm: vi.fn(),
  open: vi.fn(() => Promise.resolve(null as string | null)),
}));

vi.mock('../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri');
  return {
    ...actual,
    createEntry: mocks.createEntry,
    saveEntry: mocks.saveEntry,
    deleteEntry: mocks.deleteEntry,
    deleteEntryIfEmpty: mocks.deleteEntryIfEmpty,
    entryHasContent: mocks.entryHasContent,
    getEntriesForDate: mocks.getEntriesForDate,
    getAllEntryDates: mocks.getAllEntryDates,
    getEntryImages: mocks.getEntryImages,
    setEntryLocked: mocks.setEntryLocked,
    getLockedEntryDates: mocks.getLockedEntryDates,
    readTextFile: mocks.readTextFile,
    // No attachments in these scenarios; the strip mounts once an entry exists.
    listEntryAttachments: vi.fn(() => Promise.resolve([])),
  };
});

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: mocks.open,
}));

// handleDeleteEntry's confirm was migrated from the native confirm() to the in-app
// confirmInApp() (Task 2.3) — mock only that export; isConfirmDialogOpen() etc. stay
// real so state/ui.ts's isAnyOverlayOpen() (imported by this suite) keeps working.
vi.mock('../../state/confirm-dialog', async () => {
  const actual = await vi.importActual<typeof import('../../state/confirm-dialog')>(
    '../../state/confirm-dialog',
  );
  return {
    ...actual,
    confirmInApp: mocks.confirm,
  };
});

// The mock document is not a ProseMirror node, so `Selection.atEnd` cannot read it.
vi.mock('@tiptap/pm/state', async () => {
  const actual = await vi.importActual<typeof import('@tiptap/pm/state')>('@tiptap/pm/state');
  return { ...actual, Selection: { atEnd: () => null } };
});

vi.mock('../editor/DiaryEditor', () => {
  return {
    default: (props: {
      content: string;
      onUpdate?: (html: string) => void;
      onSetContent?: (isEmpty: boolean) => void;
      onEditorReady?: (editor: unknown) => void;
      onImportMarkdown?: () => void;
      entryMetadata?: import('../../lib/tauri').EntryMetadata | null;
      onEntryMetadataChange?: (meta: import('../../lib/tauri').EntryMetadata | null) => void;
    }) => {
      // eslint-disable-next-line no-unassigned-vars -- SolidJS assigns it through `ref`
      let shimRef!: HTMLDivElement;
      bus.onUpdate = props.onUpdate ?? null;
      bus.onSetContent = props.onSetContent ?? null;
      bus.onImportMarkdown = props.onImportMarkdown ?? null;
      bus.onEntryMetadataChange = props.onEntryMetadataChange ?? null;

      // Wire a mock editor that mirrors the surface EditorPanel reads.
      const editor = {
        isEmpty: isBlankHtml(props.content),
        isDestroyed: false,
        getHTML: () => bus.lastContent,
        getText: () => bus.lastContent.replace(/<[^>]*>/g, ''),
        commands: {
          setContent: (html: string) => {
            bus.lastContent = html;
            editor.isEmpty = isBlankHtml(html);
            bus.onSetContent?.(editor.isEmpty);
          },
          // TipTap's focus command moves DOM focus one animation frame after the call.
          focus: () => void requestAnimationFrame(() => editor.view.focus()),
          scrollIntoView: () => {},
        },
        view: { focus: () => shimRef.focus(), dispatch: () => {} },
        chain: () => {
          const record =
            (command: string) =>
            (...args: unknown[]) => {
              bus.chainCalls.push([command, ...args]);
              return chain;
            };
          const chain: MockChain = {
            focus: record('focus'),
            setHorizontalRule: record('setHorizontalRule'),
            insertContent: record('insertContent'),
            insertContentAt: record('insertContentAt'),
            run: () => true,
          };
          return chain;
        },
        state: {
          tr: { setSelection: () => null },
          doc: {
            content: { size: MOCK_DOC_SIZE },
            lastChild: null,
            // An image-only document has no text but is NOT empty — computeIsEmpty
            // relies on this to keep editorHasImages() honest.
            descendants: (fn: (node: { type: { name: string } }) => void) => {
              if (/<img\b/i.test(bus.lastContent)) fn({ type: { name: 'image' } });
            },
          },
        },
      };
      bus.mockEditor = editor;
      bus.lastContent = props.content;
      onSettled(() => {
        props.onEditorReady?.(editor);
      });

      // Mirror DiaryEditor's own content-sync effect: a programmatic content change is
      // applied to the document and reported via onSetContent (never via onUpdate).
      createEffect(
        () => props.content,
        (next) => {
          if (editor.isDestroyed || next === bus.lastContent) return;
          bus.lastContent = next;
          editor.isEmpty = isBlankHtml(next);
          props.onSetContent?.(editor.isEmpty);
        },
      );

      onCleanup(() => {
        editor.isDestroyed = true;
      });

      return (
        <div ref={shimRef} tabindex={-1} data-testid="diary-editor-shim">
          {props.content}
        </div>
      );
    },
  };
});

// ── Import-after-mock ─────────────────────────────────────────────────────────

import EditorPanel from './EditorPanel';
import { setSelectedDate, selectedEntryId, setSelectedEntryId } from '../../state/ui';
import {
  setIsSaving,
  requestNavigationConsent,
  executeReloadCallbacks,
  executeEntriesAddedCallbacks,
} from '../../state/entries';
import { setHasFocusedEditorOnUnlock } from '../../state/session';
import { setSaveNotice } from './editor-panel/saveQueue';

// ── Helpers ───────────────────────────────────────────────────────────────────

function makeEntry(overrides: Partial<DiaryEntry>): DiaryEntry {
  return {
    id: overrides.id ?? 1,
    date: overrides.date ?? '2026-04-23',
    title: overrides.title ?? '',
    text: overrides.text ?? '',
    word_count: overrides.word_count ?? 0,
    date_created: overrides.date_created ?? '2026-04-23T10:00:00Z',
    date_updated: overrides.date_updated ?? '2026-04-23T10:00:00Z',
    metadata: overrides.metadata,
    locked: overrides.locked ?? false,
  };
}

/** Drive the shim's onUpdate as TipTap would after a keystroke. */
function typeIntoEditor(html: string) {
  bus.lastContent = html;
  if (bus.mockEditor) {
    bus.mockEditor.isEmpty = !html || html === '<p></p>';
  }
  bus.onUpdate?.(html);
}

/** Flush all pending microtasks — awaits Tauri invoke + state settlement. */
async function flushMicrotasks() {
  // Let promises and already-due timers settle without advancing the save debounce.
  await vi.advanceTimersByTimeAsync(0);
}

// ── Tests ─────────────────────────────────────────────────────────────────────

describe('EditorPanel integration', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    bus.onUpdate = null;
    bus.onSetContent = null;
    bus.lastContent = '';
    bus.chainCalls = [];
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.getAllEntryDates.mockResolvedValue([]);
    mocks.getEntryImages.mockResolvedValue([]);
    mocks.saveEntry.mockResolvedValue('Saved');
    mocks.deleteEntryIfEmpty.mockResolvedValue(true);
    mocks.deleteEntry.mockResolvedValue(undefined);
    mocks.entryHasContent.mockResolvedValue(false);
    mocks.setEntryLocked.mockResolvedValue(undefined);
    mocks.getLockedEntryDates.mockResolvedValue([]);
    mocks.confirm.mockResolvedValue(true);
    setSelectedDate('2026-04-23');
    // Session flag is module-global; reset so each test starts pre-focus.
    setHasFocusedEditorOnUnlock(false);
    setSaveNotice(null);
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });

  afterEach(() => {
    vi.useRealTimers();
    setIsSaving(false);
    // Deep-link target is a module-global signal; clear it between tests.
    setSelectedEntryId(null);
  });

  it('load-then-type: loads existing entry and debounced-saves a keystroke edit', async () => {
    const existing = makeEntry({ id: 42, title: 'Morning', text: '<p>Hello</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    renderWithI18n(() => <EditorPanel />);

    // Wait for the initial load effect to resolve the getEntriesForDate Promise.
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Simulate the user typing additional content.
    typeIntoEditor('<p>Hello world</p>');
    // Debounce is 500 ms; advance past it.
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 42, 'Morning', '<p>Hello world</p>', null);
    // Must not have treated the typed content as empty (no delete).
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('lock-toggle: locking flushes content, calls setEntryLocked, and makes the entry read-only', async () => {
    const existing = makeEntry({ id: 55, title: 'Keep me', text: '<p>Body</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    const lockBtn = screen.getByTestId('entry-lock-button') as HTMLButtonElement;
    // Enabled because the loaded entry has a persisted id.
    expect(lockBtn.disabled).toBe(false);

    fireEvent.click(lockBtn);

    await waitFor(() => {
      expect(mocks.setEntryLocked).toHaveBeenCalledWith('91', 55, true);
    });
    await flushMicrotasks();

    // Locking a clean entry must not bump its last-edited timestamp.
    expect(mocks.saveEntry).not.toHaveBeenCalled();
    // Indicators refresh after the toggle.
    expect(mocks.getLockedEntryDates).toHaveBeenCalled();

    // Title input becomes read-only, reflecting the now-locked entry.
    await waitFor(() => {
      expect(screen.getByTestId('title-input')).toHaveAttribute('readonly');
    });
    // The delete button (visible only for multi-entry days) is gone here, but the lock
    // button now advertises the "unlock" affordance.
    expect(screen.getByTestId('entry-lock-button').getAttribute('aria-label')).toBe('Unlock entry');
  });

  it('lock-toggle: aborts without locking when the guard denies navigation (TODO-0104)', async () => {
    const existing = makeEntry({ id: 56, title: 'Keep me', text: '<p>Body</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    mocks.entryHasContent.mockResolvedValue(true); // on-disk row still has the old content
    mocks.confirm.mockResolvedValue(false); // user cancels the confirm dialog

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // Erase title and body — the debounce is not awaited, so no save/delete fires here.
    const titleInput = screen.getByTestId('title-input') as HTMLInputElement;
    fireEvent.input(titleInput, { target: { value: '' } });
    typeIntoEditor('<p></p>');
    await flushMicrotasks();

    const lockBtn = screen.getByTestId('entry-lock-button') as HTMLButtonElement;
    fireEvent.click(lockBtn);

    await waitFor(() => expect(mocks.entryHasContent).toHaveBeenCalledWith('91', 56));
    await flushMicrotasks();

    expect(mocks.confirm).toHaveBeenCalled();
    expect(mocks.setEntryLocked).not.toHaveBeenCalled();
    // Lock button still advertises "lock" (not "unlock") — nothing was locked.
    expect(screen.getByTestId('entry-lock-button').getAttribute('aria-label')).toBe('Lock entry');
  });

  it('switch-day-while-unsaved: flushes pending save before loading the new day', async () => {
    const day1Entry = makeEntry({
      id: 7,
      date: '2026-04-23',
      title: 'Day 1',
      text: '<p>Day 1</p>',
    });
    const day2Entry = makeEntry({
      id: 8,
      date: '2026-04-24',
      title: 'Day 2',
      text: '<p>Day 2</p>',
    });
    mocks.getEntriesForDate.mockImplementation(async (_session: string, date: string) => {
      if (date === '2026-04-23') return [day1Entry];
      if (date === '2026-04-24') return [day2Entry];
      return [];
    });

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Type an unsaved edit (queues the 500 ms debounce).
    typeIntoEditor('<p>Day 1 edited</p>');
    // Switch dates BEFORE the debounce fires.
    setSelectedDate('2026-04-24');

    // The synchronous pre-load flush path should call saveEntry(7, …) with the latest content.
    await waitFor(() => {
      expect(mocks.saveEntry).toHaveBeenCalledWith('91', 7, 'Day 1', '<p>Day 1 edited</p>', null);
    });
    await flushMicrotasks();
    expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-24');

    // Advance timers — the cancelled debounce must NOT fire an extra save against the old id.
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    const saveCalls = mocks.saveEntry.mock.calls.filter((c) => c[1] === 7);
    expect(saveCalls).toHaveLength(1);
  });

  it.each([
    [true, 'Title'],
    [false, 'Title'],
    [true, ''],
  ])('browses locked=%s title="%s" without a write', async (locked, title) => {
    const first = makeEntry({ id: 20, title: 'First', text: '<p>Text</p>' });
    const second = makeEntry({ id: 21, title, locked, text: '<p></p>', date: '2026-04-24' });
    mocks.getEntriesForDate.mockImplementation(async (_session: string, date: string) =>
      date === second.date ? [second] : [first],
    );
    renderWithI18n(() => <EditorPanel />);
    const input = () => (screen.getByTestId('title-input') as HTMLInputElement).value;
    await waitFor(() => expect(input()).toBe('First'));
    setSelectedDate(second.date);
    await waitFor(() => expect(input()).toBe(title));
    await vi.advanceTimersByTimeAsync(650);
    setSelectedDate('2026-04-23');
    await waitFor(() => expect(input()).toBe('First'));
    expect(mocks.saveEntry).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('delete-empty-on-nav: clears a blank entry when the user navigates to a new date', async () => {
    const blank = makeEntry({ id: 11, date: '2026-04-23', title: '', text: '<p></p>' });
    const other = makeEntry({ id: 12, date: '2026-04-24', title: 'Real', text: '<p>Real</p>' });
    mocks.getEntriesForDate.mockImplementation(async (_session: string, date: string) => {
      if (date === '2026-04-23') return [blank];
      if (date === '2026-04-24') return [other];
      return [];
    });

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Simulate TipTap reporting empty after the programmatic load.
    bus.onSetContent?.(true);
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    // Now switch days — the pre-load save path treats the blank current entry as delete-worthy.
    setSelectedDate('2026-04-24');
    // The real body travels to the backend now (TODO-0089) — the empty HTML shell is
    // what makes it delete-worthy, and the backend re-checks it.
    await waitFor(() => {
      expect(mocks.deleteEntryIfEmpty).toHaveBeenCalledWith('91', 11, '', '<p></p>');
    });
    await flushMicrotasks();
    expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-24');
  });

  it('keeps the first edit available for retry when creation fails', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry
      .mockRejectedValueOnce(new Error('synthetic failure'))
      .mockResolvedValueOnce(makeEntry({ id: 93, date: '2026-04-23', title: '', text: '' }));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    typeIntoEditor('<p>keep this</p>');
    await flushMicrotasks();
    expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved');
    expect(await requestNavigationConsent()).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(600);
    expect(mocks.createEntry).toHaveBeenCalledTimes(2);
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 93, '', '<p>keep this</p>', null);
  });

  it('saves the first title character after erasing a failed draft', async () => {
    mocks.createEntry
      .mockReset()
      .mockRejectedValueOnce(new Error('synthetic failure'))
      .mockResolvedValueOnce(makeEntry({ id: 94, title: '', text: '' }));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    const input = screen.getByTestId('title-input');
    fireEvent.input(input, { target: { value: 'temporary' } });
    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    fireEvent.input(input, { target: { value: '' } });
    await flushMicrotasks();
    fireEvent.input(input, { target: { value: 'X' } });
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(600);
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 94, 'X', expect.any(String), null);
  });

  it('clears a failed empty draft on navigation consent without creating an entry', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry.mockReset().mockRejectedValueOnce(new Error('synthetic failure'));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    typeIntoEditor('<p>erase me</p>');
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved'),
    );
    expect(mocks.createEntry).toHaveBeenCalledTimes(1);

    typeIntoEditor('<p></p>');
    await flushMicrotasks();
    expect(await requestNavigationConsent()).toBe(true);
    expect(mocks.createEntry).toHaveBeenCalledTimes(1);
    expect(mocks.saveEntry).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('clears a failed empty draft on cleanup without creating an entry', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry.mockReset().mockRejectedValueOnce(new Error('synthetic failure'));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    typeIntoEditor('<p>erase me</p>');
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved'),
    );

    typeIntoEditor('<p></p>');
    await flushMicrotasks();
    await expect(executeCleanupCallbacks()).resolves.toBeUndefined();
    expect(mocks.createEntry).toHaveBeenCalledTimes(1);
    expect(mocks.saveEntry).not.toHaveBeenCalled();
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('keeps a failed image draft on cleanup and retries it with its content', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry
      .mockReset()
      .mockRejectedValueOnce(new Error('synthetic failure'))
      .mockResolvedValueOnce(makeEntry({ id: 94, date: '2026-04-23' }));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    typeIntoEditor('<p><img src="image-id://7"></p>');
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved'),
    );
    expect(mocks.createEntry).toHaveBeenCalledTimes(1);

    await expect(executeCleanupCallbacks()).rejects.toThrow('Entry creation failed');
    expect(mocks.createEntry).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved');

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();
    expect(mocks.createEntry).toHaveBeenCalledTimes(2);
    expect(mocks.saveEntry).toHaveBeenCalledWith(
      '91',
      94,
      '',
      '<p><img src="image-id://7"></p>',
      null,
    );
  });

  it('resets failed creation state on reload after a restore', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry
      .mockReset()
      .mockRejectedValueOnce(new Error('synthetic failure'))
      .mockResolvedValueOnce(makeEntry({ id: 96, date: '2026-04-24' }));
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    typeIntoEditor('<p>before restore</p>');
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved'),
    );

    await executeReloadCallbacks();
    await flushMicrotasks();
    expect(bus.lastContent).toBe('');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    setSelectedDate('2026-04-24');
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-24'));
    await flushMicrotasks();
    typeIntoEditor('<p>fresh day</p>');
    await flushMicrotasks();
    expect(mocks.createEntry).toHaveBeenCalledTimes(2);
    expect(mocks.createEntry).toHaveBeenLastCalledWith('91', '2026-04-24');
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 96, '', '<p>fresh day</p>', null);
  });

  it('shows a failed retry only in the save notice, never as a duplicate import error', async () => {
    const existing = makeEntry({ id: 61, title: 'Journal', text: '<p>Original</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    mocks.saveEntry
      .mockReset()
      .mockRejectedValueOnce(new Error('save failed'))
      .mockRejectedValueOnce(new Error('save failed'))
      .mockResolvedValueOnce('Saved');
    typeIntoEditor('<p>Edit</p>');
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved');

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await flushMicrotasks();
    expect(mocks.saveEntry).toHaveBeenCalledTimes(2);
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(screen.getByRole('alert')).toHaveTextContent('Changes were not saved');

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await flushMicrotasks();
    expect(mocks.saveEntry).toHaveBeenCalledTimes(3);
    await waitFor(() => expect(screen.queryByRole('alert')).not.toBeInTheDocument());
  });

  it('create-on-first-keystroke: creates a new entry and debounces the save', async () => {
    // Start with an empty day.
    mocks.getEntriesForDate.mockResolvedValue([]);
    mocks.createEntry.mockImplementation(async (_session: string, date: string) =>
      makeEntry({ id: 99, date, title: '', text: '' }),
    );

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Simulate the first real keystroke.
    typeIntoEditor('<p>H</p>');
    // createEntry fires immediately (synchronous call, awaited inside async IIFE).
    await waitFor(() => {
      expect(mocks.createEntry).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // After createEntry resolves, the hook queues a debounced save against id=99.
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 99, '', '<p>H</p>', null);
    // Interface sanity: the shim rendered.
    expect(screen.getByTestId('diary-editor-shim')).toBeInTheDocument();
  });

  it('keeps edits after a cancelled close while creation is outstanding', async () => {
    let release!: (entry: DiaryEntry) => void;
    mocks.createEntry.mockReturnValueOnce(
      new Promise((resolve) => {
        release = resolve;
      }),
    );
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
    await flushMicrotasks();
    typeIntoEditor('<p>Before</p>');
    await waitFor(() => expect(mocks.createEntry).toHaveBeenCalled());
    const closing = executeCleanupCallbacks();
    await flushMicrotasks();
    typeIntoEditor('<p>After</p>');
    release(makeEntry({ id: 75, title: '', text: '' }));
    await closing;
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 75, '', '<p>After</p>', null);
  });

  it('ignores a late delete refresh after another date has loaded', async () => {
    const first = makeEntry({ id: 1, title: 'First', text: '<p>First</p>' });
    const second = makeEntry({ id: 2, title: 'Second', text: '<p>Second</p>' });
    const other = makeEntry({ id: 3, title: 'Other', date: '2026-04-24', text: '<p>Other</p>' });
    let release!: (entries: DiaryEntry[]) => void;
    mocks.getEntriesForDate
      .mockResolvedValueOnce([second, first])
      .mockReturnValueOnce(
        new Promise((resolve) => {
          release = resolve;
        }),
      )
      .mockResolvedValue([other]);
    renderWithI18n(() => <EditorPanel />);
    const input = () => (screen.getByTestId('title-input') as HTMLInputElement).value;
    await waitFor(() => expect(input()).toBe('Second'));
    fireEvent.click(screen.getByTestId('entry-delete-button'));
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledTimes(2));
    setSelectedDate(other.date);
    await waitFor(() => expect(input()).toBe('Other'));
    release([first]);
    await flushMicrotasks();
    expect(input()).toBe('Other');
  });

  it('creation-race: unmounting before createEntry resolves still persists the typed content', async () => {
    // Start with an empty day so the first keystroke triggers startEntryCreation.
    mocks.getEntriesForDate.mockResolvedValue([]);
    let resolveCreate!: (entry: DiaryEntry) => void;
    mocks.createEntry.mockImplementation(
      () =>
        new Promise<DiaryEntry>((resolve) => {
          resolveCreate = resolve;
        }),
    );

    const { unmount } = renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // First keystroke on a blank day — fires createEntry, but it never resolves yet.
    typeIntoEditor('<p>Unsaved thought</p>');
    await waitFor(() => {
      expect(mocks.createEntry).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Navigate away by unmounting — exactly what <Show> does when MainLayout swaps to
    // the Timeline branch. This must NOT lose the typed content (TODO-0089).
    unmount();

    // createEntry now resolves, after the component is gone.
    resolveCreate(makeEntry({ id: 101, date: '2026-04-23', title: '', text: '' }));
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 101, '', '<p>Unsaved thought</p>', null);
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('creation-race: switching dates before createEntry resolves still persists the typed content', async () => {
    // Day 1 starts empty; day 2 has its own existing entry.
    const day2Entry = makeEntry({
      id: 8,
      date: '2026-04-24',
      title: 'Day 2',
      text: '<p>Day 2</p>',
    });
    mocks.getEntriesForDate.mockImplementation(async (_session: string, date: string) => {
      if (date === '2026-04-24') return [day2Entry];
      return [];
    });
    let resolveCreate!: (entry: DiaryEntry) => void;
    mocks.createEntry.mockImplementation(
      () =>
        new Promise<DiaryEntry>((resolve) => {
          resolveCreate = resolve;
        }),
    );

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => {
      expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // First keystroke on the blank day 1 — fires createEntry, never resolves yet.
    typeIntoEditor('<p>Day 1 unsaved</p>');
    await waitFor(() => {
      expect(mocks.createEntry).toHaveBeenCalledWith('91', '2026-04-23');
    });
    await flushMicrotasks();

    // Switch dates before the in-flight creation resolves.
    setSelectedDate('2026-04-24');
    await flushMicrotasks();

    // createEntry now resolves — this must save-or-delete by id directly, without
    // clobbering the day-2 UI state that has already loaded.
    resolveCreate(makeEntry({ id: 102, date: '2026-04-23', title: '', text: '' }));
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 102, '', '<p>Day 1 unsaved</p>', null);
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();

    // Day 2's own load proceeded correctly and was not disturbed by the flush.
    expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-24');
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Day 2'),
    );
  });

  // ── TODO-0089: body-wipe races ─────────────────────────────────────────────
  //
  // The shared signature of every case below is `save_entry(id, title, '')` — the entry
  // row survives with its title, and the body is gone. It happens whenever the editor
  // commits WHICH entry it is editing before it knows WHAT that entry contains, because
  // every flush-before-navigating-away path then reads those two from live signals.

  it('superseded load: a load abandoned mid-hydration must not let the next flush write an empty body', async () => {
    const withImage = makeEntry({
      id: 31,
      date: '2026-04-23',
      title: 'Has image',
      text: '<p>Body</p><img src="image-id://5">',
    });
    const day2 = makeEntry({ id: 32, date: '2026-04-24', title: 'Day 2', text: '<p>Day 2</p>' });
    mocks.getEntriesForDate.mockImplementation(async (_session: string, date: string) =>
      date === '2026-04-23' ? [withImage] : [day2],
    );
    // Hang the image lookup so the day-1 load can never reach its commit.
    mocks.getEntryImages.mockImplementation(() => new Promise(() => {}));

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // Nothing was committed: no id, no title, no body — the editor is coherently blank.
    expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('');

    // Navigate away while that load is still stuck. The pre-load flush must find nothing
    // to write rather than pairing entry 31's id+title with the empty document.
    mocks.getEntryImages.mockResolvedValue([]);
    setSelectedDate('2026-04-24');
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Day 2'),
    );
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();

    expect(mocks.saveEntry).not.toHaveBeenCalledWith(31, expect.anything(), '', expect.anything());
    expect(mocks.saveEntry.mock.calls.filter((c) => c[1] === 31)).toHaveLength(0);
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('image lookup failure: falls back to the raw body instead of hydrating an empty one', async () => {
    const withImage = makeEntry({
      id: 41,
      date: '2026-04-23',
      title: 'Has image',
      text: '<p>Body</p><img src="image-id://5">',
    });
    mocks.getEntriesForDate.mockResolvedValue([withImage]);
    mocks.getEntryImages.mockRejectedValue(new Error('image store unavailable'));

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // The entry still hydrated — with unresolved refs, which is a display-only degradation.
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Has image'),
    );

    // A title edit after that failure must carry the real body, never an empty one.
    fireEvent.input(screen.getByTestId('title-input'), { target: { value: 'Retitled' } });
    await flushMicrotasks();
    setSelectedDate('2026-04-24');
    await waitFor(() => expect(mocks.saveEntry).toHaveBeenCalled());
    await flushMicrotasks();

    const call = mocks.saveEntry.mock.calls.find((c) => c[1] === 41);
    expect(call).toBeDefined();
    expect(call![3]).toContain('image-id://5');
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('keeps the editor mounted while a navigation save stalls or fails and permits retry', async () => {
    const existing = makeEntry({ id: 61, title: 'Journal', text: '<p>Original</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    const { unmount } = renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    let fail!: () => void;
    mocks.saveEntry.mockReturnValueOnce(
      new Promise<void>((_, reject) => {
        fail = reject;
      }),
    );
    typeIntoEditor('<p>Still here</p>');
    const pending = requestNavigationConsent();
    await flushMicrotasks();
    expect(mocks.saveEntry).toHaveBeenCalledTimes(1);
    fail();
    expect(await pending).toBe(false);
    expect(await requestNavigationConsent()).toBe(true);
    expect(mocks.saveEntry).toHaveBeenCalledTimes(2);
    expect(mocks.saveEntry).toHaveBeenLastCalledWith(
      '91',
      61,
      'Journal',
      '<p>Still here</p>',
      null,
    );
    unmount();
  });

  it('unmount with a pending debounce: the queued content is flushed, not dropped', async () => {
    const existing = makeEntry({ id: 61, title: 'Journal', text: '<p>Original</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    const { unmount } = renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // Type, then unmount inside the 500 ms debounce window — this is the Timeline toggle
    // (<Show> swap in MainLayout), which used to cancel the save and write nothing.
    typeIntoEditor('<p>Original plus more</p>');
    unmount();
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith(
      '91',
      61,
      'Journal',
      '<p>Original plus more</p>',
      null,
    );
    expect(mocks.deleteEntryIfEmpty).not.toHaveBeenCalled();
  });

  it('discards a queued edit on whole-journal restore and reopens the restored body', async () => {
    const original = makeEntry({ id: 61, title: 'Journal', text: '<p>Original</p>' });
    const restored = makeEntry({ id: 61, title: 'Journal', text: '<p>Restored</p>' });
    mocks.getEntriesForDate.mockResolvedValue([original]);
    const { unmount } = renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(bus.lastContent).toBe('<p>Original</p>'));

    typeIntoEditor('<p>Unsaved before restore</p>');
    mocks.getEntriesForDate.mockResolvedValue([restored]);
    await executeReloadCallbacks();
    await waitFor(() => expect(bus.lastContent).toBe('<p>Restored</p>'));
    await vi.advanceTimersByTimeAsync(1000);
    unmount();
    await flushMicrotasks();
    expect(
      mocks.saveEntry.mock.calls.some((call) => call[3] === '<p>Unsaved before restore</p>'),
    ).toBe(false);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(bus.lastContent).toBe('<p>Restored</p>'));
  });

  it('type-before-load: a keystroke racing the initial load creates no entry and no wrong-id save', async () => {
    const existing = makeEntry({ id: 71, title: 'Loaded', text: '<p>Loaded body</p>' });
    let resolveLoad!: (entries: DiaryEntry[]) => void;
    mocks.getEntriesForDate.mockImplementation(
      () =>
        new Promise<DiaryEntry[]>((resolve) => {
          resolveLoad = resolve;
        }),
    );

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // The user types into the still-blank editor before the day's entry arrives.
    typeIntoEditor('<p>Raced keystroke</p>');
    await flushMicrotasks();
    // Creation is deferred, not fired — otherwise the day ends up with a duplicate entry.
    expect(mocks.createEntry).not.toHaveBeenCalled();

    resolveLoad([existing]);
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();

    // The load supplied a real entry, so the deferred creation is dropped.
    expect(mocks.createEntry).not.toHaveBeenCalled();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Loaded'),
    );
    // No write may name any id other than the one that actually loaded.
    for (const call of mocks.saveEntry.mock.calls) expect(call[1]).toBe(71);
    for (const call of mocks.deleteEntryIfEmpty.mock.calls) expect(call[1]).toBe(71);
    // And nothing wiped entry 71's body.
    expect(mocks.saveEntry).not.toHaveBeenCalledWith(71, expect.anything(), '', expect.anything());
  });

  it('word-count display: updates when content changes', async () => {
    const existing = makeEntry({ id: 42, title: 'Morning', text: '<p>Hello</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // After load, countWordsInHtml('<p>Hello</p>') = 1 word.
    await waitFor(() => expect(screen.getByText('1 word')).toBeInTheDocument());

    // Typing plain text keeps the mock getText() clean: no tag fragments.
    typeIntoEditor('hello world');
    await waitFor(() => expect(screen.getByText('2 words')).toBeInTheDocument());
  });

  it('save-status footer: shows "Saving..." while isSaving is true', async () => {
    mocks.getEntriesForDate.mockResolvedValue([]);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    expect(screen.queryByText('Saving...')).not.toBeInTheDocument();

    setIsSaving(true);
    await waitFor(() => expect(screen.getByText('Saving...')).toBeInTheDocument());

    setIsSaving(false);
    await waitFor(() => expect(screen.queryByText('Saving...')).not.toBeInTheDocument());
  });

  it('entry-metadata-preserved: metadata survives a debounced keystroke save', async () => {
    // Entry has a font default already set
    const existing = makeEntry({
      id: 42,
      title: 'Styled',
      text: '<p>Old content</p>',
      metadata: { fontFamily: 'Merriweather', fontSize: 18 },
    });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    mocks.saveEntry.mockResolvedValue('Saved');
    mocks.getAllEntryDates.mockResolvedValue(['2026-04-23']);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // Simulate a keystroke (no metadata change — just content edit)
    typeIntoEditor('<p>New content</p>');
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    // saveEntry must carry the existing metadata through
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 42, 'Styled', '<p>New content</p>', {
      fontFamily: 'Merriweather',
      fontSize: 18,
    });
  });

  it.each([
    { name: 'setting', before: null, after: { fontFamily: 'Merriweather', fontSize: 18 } },
    { name: 'clearing', before: { fontFamily: 'Merriweather', fontSize: 18 }, after: null },
  ])('entry-metadata-change: $name the default font saves the new value', async (change) => {
    const existing = makeEntry({
      id: 42,
      title: 'Styled',
      text: '<p>Body</p>',
      metadata: change.before ?? undefined,
    });
    mocks.getEntriesForDate.mockResolvedValue([existing]);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // No later keystroke: the metadata change alone must carry the new value.
    bus.onEntryMetadataChange?.(change.after);
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledTimes(1);
    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 42, 'Styled', '<p>Body</p>', change.after);
  });

  it("metadata-cleared-on-delete: after deleting entry-with-metadata, the next save uses the remaining entry's own metadata (null)", async () => {
    // entryWithMeta has higher id → newest; entryNoMeta is older.
    // Backend returns newest-first → [entryWithMeta, entryNoMeta].
    const entryWithMeta = makeEntry({
      id: 20,
      title: 'Styled',
      text: '<p>Styled</p>',
      metadata: { fontFamily: 'Merriweather', fontSize: 18 },
    });
    const entryNoMeta = makeEntry({ id: 10, title: 'Plain', text: '<p>Plain</p>' });

    mocks.getEntriesForDate
      .mockResolvedValueOnce([entryWithMeta, entryNoMeta]) // initial load
      .mockResolvedValueOnce([entryNoMeta]); // refresh after delete
    mocks.getAllEntryDates.mockResolvedValue(['2026-04-23']);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    // reversed → [entryNoMeta (idx 0), entryWithMeta (idx 1)]; startIndex = 1 → entryWithMeta active

    // Click delete — EntryNavBar is visible because there are 2 entries.
    const deleteBtn = screen.getByTestId('entry-delete-button');
    fireEvent.click(deleteBtn);

    await waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 20));
    await flushMicrotasks();
    // entryNoMeta is now active; its metadata is null.

    typeIntoEditor('<p>Plain edited</p>');
    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();

    expect(mocks.saveEntry).toHaveBeenCalledWith('91', 10, 'Plain', '<p>Plain edited</p>', null);
  });

  it('import-markdown: shows error banner when readTextFile fails', async () => {
    const existing = makeEntry({ id: 42, title: '', text: '' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    mocks.open.mockResolvedValueOnce('/home/user/notes.md');
    mocks.readTextFile.mockRejectedValueOnce(new Error('permission denied'));

    bus.onImportMarkdown?.();
    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    expect(screen.getByText('permission denied')).toBeInTheDocument();
    expect(mocks.saveEntry).not.toHaveBeenCalled();
  });

  it('import-markdown: appends to a non-empty entry without a horizontal rule', async () => {
    const existing = makeEntry({ id: 42, title: 'Day', text: '<p>Existing text</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(bus.lastContent).toBe('<p>Existing text</p>'));
    await flushMicrotasks();

    mocks.open.mockResolvedValueOnce('/home/user/notes.md');
    mocks.readTextFile.mockResolvedValueOnce('## Health');

    bus.onImportMarkdown?.();
    await waitFor(() => expect(bus.chainCalls).not.toEqual([]));

    const inserts = bus.chainCalls.filter(([command]) => command.startsWith('insertContent'));
    expect(inserts).toEqual([
      [
        'insertContentAt',
        { from: MOCK_DOC_SIZE, to: MOCK_DOC_SIZE },
        expect.stringContaining('<h2>Health</h2>'),
      ],
    ]);
    expect(bus.chainCalls.map(([command]) => command)).not.toContain('setHorizontalRule');
  });

  it('import-markdown: drops remote images and unsupported markup of the file', async () => {
    const existing = makeEntry({ id: 42, title: 'Day', text: '<p>Existing text</p>' });
    mocks.getEntriesForDate.mockResolvedValue([existing]);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(bus.lastContent).toBe('<p>Existing text</p>'));
    await flushMicrotasks();

    mocks.open.mockResolvedValueOnce('/home/user/notes.md');
    mocks.readTextFile.mockResolvedValueOnce(
      '**Text**![x](https://e.example/a.png)<span style="position: fixed">b</span>',
    );

    bus.onImportMarkdown?.();
    await waitFor(() => expect(bus.chainCalls).not.toEqual([]));

    const inserts = bus.chainCalls.filter(([command]) => command.startsWith('insertContent'));
    expect(inserts[0][2]).toContain('<p><strong>Text</strong><span>b</span></p>');
  });

  it('deep-link-found: opens the requested entry within the day, not the newest, and clears the target', async () => {
    // Backend returns newest-first: [id 20 'Newest', id 10 'Older'].
    // fetchEntriesOrdered reverses → [id 10 (idx 0, button 1), id 20 (idx 1, button 2, newest)].
    const newest = makeEntry({ id: 20, title: 'Newest', text: '<p>Newest</p>' });
    const older = makeEntry({ id: 10, title: 'Older', text: '<p>Older</p>' });
    mocks.getEntriesForDate.mockResolvedValue([newest, older]);

    // Deep-link to the non-newest entry BEFORE mount so loadEntriesForDate consumes it.
    setSelectedEntryId(10);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    // Editor landed on the deep-linked entry (idx 0 / button 1), not the day's newest.
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Older'),
    );
    expect(screen.getByTestId('entry-number-button-1').getAttribute('aria-current')).toBe('true');
    expect(screen.getByTestId('entry-number-button-2').getAttribute('aria-current')).toBeNull();
    // One-shot: the target was cleared once consumed.
    expect(selectedEntryId()).toBeNull();
  });

  // ── TODO-0104: canLeaveCurrentEntry via navigateToEntry ──────────────────────

  it("navigateToEntry: cancelling the confirm dialog restores the erased entry's real content and leaves dayEntries/currentIndex unchanged", async () => {
    const older = makeEntry({ id: 42, title: 'Keep', text: '<p>Keep</p>' });
    const current = makeEntry({ id: 43, title: 'Erase me', text: '<p>Real content</p>' });
    mocks.getEntriesForDate.mockResolvedValue([current, older]);
    mocks.entryHasContent.mockResolvedValue(true); // on-disk row still has the old content
    mocks.confirm.mockResolvedValue(false); // user cancels

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    // No deep link → lands on the newest (button 2, id 43).
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Erase me'),
    );

    // Erase title and body (debounce not awaited — no save/delete fires here).
    fireEvent.input(screen.getByTestId('title-input'), { target: { value: '' } });
    typeIntoEditor('<p></p>');
    await flushMicrotasks();

    fireEvent.click(screen.getByTestId('entry-number-button-1')); // navigate to `older`
    await waitFor(() => expect(mocks.entryHasContent).toHaveBeenCalledWith('91', 43));
    await flushMicrotasks();

    expect(mocks.confirm).toHaveBeenCalled();
    expect(mocks.deleteEntry).not.toHaveBeenCalled();
    // Restored from disk — no longer blank.
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Erase me'),
    );
    expect(bus.mockEditor.getHTML()).toBe('<p>Real content</p>');
    expect(screen.getByTestId('entry-number-button-2').getAttribute('aria-current')).toBe('true');
  });

  it("navigateToEntry: cancelling the confirm dialog restores the correct entry when it is not the day's newest", async () => {
    const newest = makeEntry({ id: 50, title: 'Newest', text: '<p>Newest content</p>' });
    const older = makeEntry({ id: 20, title: 'Erase me', text: '<p>Real older content</p>' });
    // Backend newest-first: [50, 20] -> fetchEntriesOrdered reverses to [older (idx 0), newest (idx 1)].
    mocks.getEntriesForDate.mockResolvedValue([newest, older]);
    mocks.entryHasContent.mockResolvedValue(true);
    mocks.confirm.mockResolvedValue(false);

    // Deep-link to the older entry so it is the one open, not the day's default newest.
    setSelectedEntryId(20);
    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Erase me'),
    );

    fireEvent.input(screen.getByTestId('title-input'), { target: { value: '' } });
    typeIntoEditor('<p></p>');
    await flushMicrotasks();

    fireEvent.click(screen.getByTestId('entry-number-button-2')); // navigate to the newest
    await waitFor(() => expect(mocks.entryHasContent).toHaveBeenCalledWith('91', 20));
    await flushMicrotasks();

    expect(mocks.deleteEntry).not.toHaveBeenCalled();
    // Restored entry 20's real content on entry-number-button-1 (idx 0) — not entry 50's.
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Erase me'),
    );
    expect(bus.mockEditor.getHTML()).toBe('<p>Real older content</p>');
    expect(screen.getByTestId('entry-number-button-1').getAttribute('aria-current')).toBe('true');
  });

  it('navigateToEntry: confirming the dialog hard-deletes the entry and navigates to the target', async () => {
    const older = makeEntry({ id: 42, title: 'Keep', text: '<p>Keep</p>' });
    const current = makeEntry({ id: 43, title: 'Erase me', text: '<p>Real content</p>' });
    mocks.getEntriesForDate
      .mockResolvedValueOnce([current, older]) // initial load
      .mockResolvedValueOnce([older]); // refresh after the confirmed delete
    mocks.entryHasContent.mockResolvedValue(true);
    mocks.confirm.mockResolvedValue(true); // user confirms

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Erase me'),
    );

    fireEvent.input(screen.getByTestId('title-input'), { target: { value: '' } });
    typeIntoEditor('<p></p>');
    await flushMicrotasks();

    fireEvent.click(screen.getByTestId('entry-number-button-1'));
    await waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 43));
    await flushMicrotasks();

    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Keep'),
    );
  });

  it('navigateToEntry: a genuinely blank entry (never had content) navigates away silently, no dialog', async () => {
    const blank = makeEntry({ id: 44, title: '', text: '' });
    const other = makeEntry({ id: 45, title: 'Other', text: '<p>Other</p>' });
    mocks.getEntriesForDate.mockResolvedValue([other, blank]);
    // Default beforeEach value (entryHasContent → false) is exactly the case under test —
    // asserted explicitly here rather than relied on implicitly.
    mocks.entryHasContent.mockResolvedValue(false);

    // Deep-link onto the blank entry so it is the one being navigated away FROM.
    setSelectedEntryId(44);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe(''),
    );

    fireEvent.click(screen.getByTestId('entry-number-button-2')); // navigate to `other`
    await waitFor(() => expect(mocks.entryHasContent).toHaveBeenCalledWith('91', 44));
    await flushMicrotasks();

    expect(mocks.confirm).not.toHaveBeenCalled();
    // The soft-delete path (not canLeaveCurrentEntry's own hard delete) removed it.
    expect(mocks.deleteEntryIfEmpty).toHaveBeenCalled();
    expect(mocks.deleteEntry).not.toHaveBeenCalled();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Other'),
    );
  });

  it('deep-link-not-found: falls back to the day newest when the target id is absent', async () => {
    const newest = makeEntry({ id: 20, title: 'Newest', text: '<p>Newest</p>' });
    const older = makeEntry({ id: 10, title: 'Older', text: '<p>Older</p>' });
    mocks.getEntriesForDate.mockResolvedValue([newest, older]);

    // Target id not present in this day → fallback to the newest (idx length-1).
    setSelectedEntryId(999);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();

    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Newest'),
    );
    expect(screen.getByTestId('entry-number-button-2').getAttribute('aria-current')).toBe('true');
    // Still cleared even though there was no match.
    expect(selectedEntryId()).toBeNull();
  });

  it('same-day deep-link: navigates within the already-open date and clears the target', async () => {
    // Two entries on the open date; initial load settles on the newest (id 20).
    const newest = makeEntry({ id: 20, title: 'Newest', text: '<p>Newest</p>' });
    const older = makeEntry({ id: 10, title: 'Older', text: '<p>Older</p>' });
    mocks.getEntriesForDate.mockResolvedValue([newest, older]);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    // Settled on the newest (button 2).
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Newest'),
    );

    // Deep-link to another entry on the SAME date — the date effect won't re-fire, so the
    // same-day effect (EditorPanel.tsx:103) drives navigation via nav.navigateToEntry.
    setSelectedEntryId(10);
    await flushMicrotasks();

    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Older'),
    );
    expect(screen.getByTestId('entry-number-button-1').getAttribute('aria-current')).toBe('true');
    expect(selectedEntryId()).toBeNull();
  });

  it('same-day deep-link: a cross-date id no-ops and is left for loadEntriesForDate', async () => {
    const newest = makeEntry({ id: 20, title: 'Newest', text: '<p>Newest</p>' });
    const older = makeEntry({ id: 10, title: 'Older', text: '<p>Older</p>' });
    mocks.getEntriesForDate.mockResolvedValue([newest, older]);

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Newest'),
    );

    // An id not in the current day's entries: the same-day effect finds idx < 0 and no-ops,
    // leaving the signal set for a future loadEntriesForDate to consume.
    setSelectedEntryId(777);
    await flushMicrotasks();

    // Still on the newest; the target was NOT cleared by the same-day effect.
    expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Newest');
    expect(selectedEntryId()).toBe(777);
  });

  // Regression: reproduces SearchResults.tsx's handleResultClick exactly — a click on a
  // same-day search result sets the deep-link id, which synchronously fires the same-day
  // effect above (→ navigateToEntry → canLeaveCurrentEntry), and then — without awaiting
  // that — the click's own guarded requestDateAndViewChange calls the guard again via
  // requestNavigationConsent. Both calls used to run canLeaveCurrentEntry independently,
  // each producing its own confirmInApp() call; the second silently overwrote the first's
  // pendingResolve (confirm-dialog.ts), permanently hanging the first caller and leaving
  // the same-day navigation stuck on the just-deleted entry even though the delete itself
  // completed. The fix coalesces concurrent callers (useEntryLifecycle.ts's
  // `leaveCheckInFlight`) so this now shows one dialog and completes the navigation.
  it('same-day deep-link raced with a concurrent guard call shows exactly one dialog and completes the navigation', async () => {
    const newest = makeEntry({ id: 20, title: 'Newest', text: '<p>Newest</p>' });
    const older = makeEntry({ id: 10, title: 'Older', text: '<p>Older</p>' });
    mocks.getEntriesForDate
      .mockResolvedValueOnce([newest, older]) // initial load
      .mockResolvedValueOnce([older]); // refresh after the confirmed delete
    mocks.entryHasContent.mockResolvedValue(true); // on-disk row still has the old content
    mocks.confirm.mockResolvedValue(true); // user confirms

    renderWithI18n(() => <EditorPanel />);
    await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
    await flushMicrotasks();
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Newest'),
    );

    // Erase the open entry's content, as a real search-result click would find it.
    fireEvent.input(screen.getByTestId('title-input'), { target: { value: '' } });
    typeIntoEditor('<p></p>');
    await flushMicrotasks();

    // The race: set the deep-link target, then — without awaiting the effect it triggers —
    // call the same guard a second, concurrent time, exactly as handleResultClick's own
    // requestDateAndViewChange does.
    setSelectedEntryId(10);
    const guardResult = requestNavigationConsent();

    await waitFor(() => expect(mocks.deleteEntry).toHaveBeenCalledWith('91', 20));
    expect(await guardResult).toBe(true);

    // Exactly one dialog for the one user action, not one orphaned per concurrent caller.
    expect(mocks.confirm).toHaveBeenCalledTimes(1);
    // The same-day effect's own navigateToEntry call must have actually completed — not
    // hung awaiting a never-resolving confirmInApp promise — landing on the deep-link
    // target rather than staying stuck on the just-deleted entry.
    await waitFor(() =>
      expect((screen.getByTestId('title-input') as HTMLInputElement).value).toBe('Older'),
    );
    expect(selectedEntryId()).toBeNull();
  });

  describe('entries added by an import (TODO-0197)', () => {
    const first = makeEntry({ id: 1, title: 'First', text: '<p>First</p>' });
    const second = makeEntry({ id: 2, title: 'Second', text: '<p>Second</p>' });
    const imported = makeEntry({ id: 3, title: 'Imported', text: '<p>Imported</p>' });
    const activeNumbers = () =>
      screen
        .queryAllByTestId(/^entry-number-button-/)
        .map((button) => button.getAttribute('aria-current') === 'true');
    const title = () => (screen.getByTestId('title-input') as HTMLInputElement).value;

    const renderDay = async (entries: DiaryEntry[]) => {
      mocks.getEntriesForDate.mockResolvedValue(entries);
      renderWithI18n(() => <EditorPanel />);
      await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalled());
      await flushMicrotasks();
    };

    it('lists the new entry and keeps the open entry and its unsaved text', async () => {
      await renderDay([second, first]);
      fireEvent.click(screen.getByTestId('entry-number-button-1'));
      await waitFor(() => expect(title()).toBe('First'));
      await flushMicrotasks();
      typeIntoEditor('<p>First, edited</p>');

      mocks.getEntriesForDate.mockResolvedValue([imported, second, first]);
      await executeEntriesAddedCallbacks();
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([true, false, false]);
      expect(title()).toBe('First');
      expect(bus.lastContent).toBe('<p>First, edited</p>');
      expect(mocks.saveEntry).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(600);
      await flushMicrotasks();
      expect(mocks.saveEntry).toHaveBeenCalledTimes(1);
      expect(mocks.saveEntry).toHaveBeenCalledWith('91', 1, 'First', '<p>First, edited</p>', null);
    });

    it('opens the new entry on an empty day', async () => {
      await renderDay([]);

      mocks.getEntriesForDate.mockResolvedValue([imported]);
      await executeEntriesAddedCallbacks();
      await flushMicrotasks();

      expect(title()).toBe('Imported');
      expect(bus.lastContent).toBe('<p>Imported</p>');
      expect(mocks.createEntry).not.toHaveBeenCalled();
    });

    it('keeps a draft whose creation failed, and lists the new entry after the retry', async () => {
      await renderDay([]);
      mocks.createEntry.mockRejectedValueOnce(new Error('disk full'));
      typeIntoEditor('<p>Draft</p>');
      await flushMicrotasks();

      mocks.getEntriesForDate.mockResolvedValue([imported]);
      await executeEntriesAddedCallbacks();
      await flushMicrotasks();
      expect(bus.lastContent).toBe('<p>Draft</p>');
      expect(title()).toBe('');

      const created = makeEntry({ id: 4 });
      mocks.createEntry.mockResolvedValue(created);
      mocks.getEntriesForDate.mockResolvedValue([created, imported]);
      fireEvent.click(screen.getByRole('button', { name: 'Save' }));
      await flushMicrotasks();
      expect(activeNumbers()).toEqual([false, true]);
      expect(bus.lastContent).toBe('<p>Draft</p>');
    });

    it('reads the day again when the first load is still in flight', async () => {
      let resolveOld!: (entries: DiaryEntry[]) => void;
      mocks.getEntriesForDate.mockReturnValueOnce(
        new Promise<DiaryEntry[]>((resolve) => {
          resolveOld = resolve;
        }),
      );
      renderWithI18n(() => <EditorPanel />);
      await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledTimes(1));

      mocks.getEntriesForDate.mockResolvedValue([imported, first]);
      await executeEntriesAddedCallbacks();
      resolveOld([first]);
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([false, true]);
      expect(title()).toBe('Imported');
    });

    it('drops a read that is older than a change of the list', async () => {
      await renderDay([first]);
      let resolveOld!: (entries: DiaryEntry[]) => void;
      mocks.getEntriesForDate.mockReturnValueOnce(
        new Promise<DiaryEntry[]>((resolve) => {
          resolveOld = resolve;
        }),
      );
      const refresh = executeEntriesAddedCallbacks();
      fireEvent.click(screen.getByTestId('entry-lock-button'));
      await waitFor(() => expect(screen.getByTestId('title-input')).toHaveAttribute('readonly'));

      mocks.getEntriesForDate.mockResolvedValue([imported, { ...first, locked: true }]);
      resolveOld([imported, first]);
      await refresh;
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([true, false]);
      expect(screen.getByTestId('title-input')).toHaveAttribute('readonly');
    });

    /** A promise that the test settles by hand. */
    const deferred = <T,>() => {
      let resolve!: (value: T) => void;
      let reject!: (error: Error) => void;
      const promise = new Promise<T>((res, rej) => {
        resolve = res;
        reject = rej;
      });
      return { promise, resolve, reject };
    };

    it.each([-1, 0, 1])('sees a lock toggle, offset %i', async (offset) => {
      await renderDay([first]);
      const read = deferred<DiaryEntry[]>();
      const lock = deferred<void>();
      mocks.setEntryLocked.mockReturnValueOnce(lock.promise);
      fireEvent.click(screen.getByTestId('entry-lock-button'));
      await waitFor(() => expect(mocks.setEntryLocked).toHaveBeenCalled());
      mocks.getEntriesForDate.mockReturnValueOnce(read.promise);
      const refresh = executeEntriesAddedCallbacks();
      mocks.getEntriesForDate.mockResolvedValue([imported, { ...first, locked: true }]);

      // The write is visible to untracked reads only after a microtask of Solid, so try each
      // order of the two results around it.
      const settle = [() => lock.resolve(), () => read.resolve([imported, first])];
      if (offset < 0) settle.reverse();
      settle[0]();
      for (let i = 0; i < Math.abs(offset); i++) await Promise.resolve();
      settle[1]();
      await refresh;
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([true, false]);
      expect(screen.getByTestId('title-input')).toHaveAttribute('readonly');
    });

    it('sees an erased title that Solid has not committed yet', async () => {
      await renderDay([]);
      mocks.createEntry.mockRejectedValueOnce(new Error('disk full'));
      fireEvent.input(screen.getByTestId('title-input'), { target: { value: 'Draft' } });
      await flushMicrotasks();

      mocks.getEntriesForDate.mockResolvedValue([imported]);
      fireEvent.input(screen.getByTestId('title-input'), { target: { value: '' } });
      await executeEntriesAddedCallbacks();
      await flushMicrotasks();

      expect(title()).toBe('Imported');
    });

    it('does not let the read of a new entry hide entries that were added during it', async () => {
      await renderDay([]);
      const created = makeEntry({ id: 2 });
      const read = deferred<DiaryEntry[]>();
      mocks.createEntry.mockResolvedValue(created);
      mocks.getEntriesForDate.mockReturnValueOnce(read.promise);
      typeIntoEditor('<p>Typed</p>');
      await flushMicrotasks();

      mocks.getEntriesForDate.mockResolvedValue([imported, created]);
      await executeEntriesAddedCallbacks();
      read.resolve([created]);
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([true, false]);
      expect(bus.lastContent).toBe('<p>Typed</p>');
    });

    it('lists the new entry after a leave check that claimed the creation is denied', async () => {
      await renderDay([]);
      const created = makeEntry({ id: 4 });
      const creation = deferred<DiaryEntry>();
      mocks.createEntry.mockReturnValueOnce(creation.promise);
      mocks.saveEntry.mockRejectedValueOnce(new Error('disk full'));
      typeIntoEditor('<p>Typed</p>');
      await flushMicrotasks();
      const consent = requestNavigationConsent();

      mocks.getEntriesForDate.mockResolvedValue([created, imported]);
      await executeEntriesAddedCallbacks();
      creation.resolve(created);
      expect(await consent).toBe(false);
      await flushMicrotasks();

      expect(activeNumbers()).toEqual([false, true]);
      expect(bus.lastContent).toBe('<p>Typed</p>');
    });

    it('opens the new entry after the user drops a draft whose creation failed', async () => {
      await renderDay([]);
      mocks.createEntry.mockRejectedValueOnce(new Error('disk full'));
      typeIntoEditor('<p>Draft</p>');
      await flushMicrotasks();
      mocks.getEntriesForDate.mockResolvedValue([imported]);
      await executeEntriesAddedCallbacks();

      typeIntoEditor('<p></p>');
      await flushMicrotasks();
      fireEvent.click(screen.getByRole('button', { name: 'Save' }));
      await flushMicrotasks();

      expect(title()).toBe('Imported');
      expect(mocks.createEntry).toHaveBeenCalledTimes(1);
    });

    it.each(['resolves', 'rejects'])('ignores a read that %s after the unmount', async (how) => {
      mocks.getEntriesForDate.mockResolvedValue([first]);
      const { unmount } = renderWithI18n(() => <EditorPanel />);
      await flushMicrotasks();
      const read = deferred<DiaryEntry[]>();
      mocks.getEntriesForDate.mockReturnValueOnce(read.promise);
      const refresh = executeEntriesAddedCallbacks();
      const calls = mocks.getEntriesForDate.mock.calls.length;
      unmount();
      if (how === 'resolves') read.resolve([imported, first]);
      else read.reject(new Error('journal locked'));

      await expect(refresh).resolves.toBeUndefined();
      await executeEntriesAddedCallbacks();
      expect(mocks.getEntriesForDate).toHaveBeenCalledTimes(calls);
    });

    it('keeps the list when the read fails', async () => {
      await renderDay([second, first]);
      mocks.getEntriesForDate.mockRejectedValueOnce(new Error('read failed'));
      await executeEntriesAddedCallbacks();
      await flushMicrotasks();
      expect(activeNumbers()).toEqual([false, true]);
      expect(title()).toBe('Second');
    });
  });

  describe('focus-on-unlock', () => {
    const rafQueue = new Map<number, FrameRequestCallback>();
    let nextFrameId = 1;

    const runFrame = () => {
      const pending = [...rafQueue.values()];
      rafQueue.clear();
      pending.forEach((cb) => cb(0));
    };

    const renderUnlockedPanel = async () => {
      renderWithI18n(() => <EditorPanel />);
      await waitFor(() => expect(mocks.getEntriesForDate).toHaveBeenCalledWith('91', '2026-04-23'));
      await flushMicrotasks();
      await waitFor(() => expect(rafQueue.size).toBeGreaterThan(0));
    };

    beforeEach(() => {
      rafQueue.clear();
      vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
        rafQueue.set(nextFrameId, cb);
        return nextFrameId++;
      });
      vi.stubGlobal('cancelAnimationFrame', (id: number) => rafQueue.delete(id));
    });

    afterEach(() => {
      vi.unstubAllGlobals();
    });

    it('moves focus to the editor when the user has not used the app yet', async () => {
      await renderUnlockedPanel();
      runFrame();
      expect(screen.getByTestId('diary-editor-shim')).toHaveFocus();
    });

    it.each([
      ['a key press', (el: HTMLElement) => fireEvent.keyDown(el, { key: 'B' })],
      ['a pointer press', (el: HTMLElement) => fireEvent.pointerDown(el)],
    ])('leaves focus in the title after %s before the frame', async (_name, act) => {
      await renderUnlockedPanel();
      const title = screen.getByTestId('title-input');
      title.focus();
      act(title);
      await flushMicrotasks();
      runFrame();
      runFrame();
      expect(title).toHaveFocus();
    });

    it('does not move focus again in a later frame', async () => {
      await renderUnlockedPanel();
      runFrame();
      const title = screen.getByTestId('title-input');
      title.focus();
      runFrame();
      expect(title).toHaveFocus();
    });

    it('does not focus an editor destroyed between scheduling and the frame', async () => {
      // A lock can tear the editor down before the frame runs. A destroyed TipTap editor has no
      // view or command manager, so any use of it throws.
      await renderUnlockedPanel();
      const focusSpy = vi.spyOn(bus.mockEditor.view, 'focus');
      bus.mockEditor.isDestroyed = true;
      runFrame();
      runFrame();
      expect(focusSpy).not.toHaveBeenCalled();
    });
  });
});
