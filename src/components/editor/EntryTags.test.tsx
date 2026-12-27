import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import {
  loadAllTags,
  resetTagsState,
  activeTagFilter,
  setTagFilter,
  tagFilteredDates,
} from '../../state/tags';
import { setIsSidebarCollapsed, setIsTagManagerOpen } from '../../state/ui';
import type { Tag } from '../../lib/tauri';

const mocks = vi.hoisted(() => ({
  getAllTags: vi.fn(),
  getTagsForEntry: vi.fn(),
  getEntryDatesByTag: vi.fn(),
  addTagToEntry: vi.fn(),
  removeTagFromEntry: vi.fn(),
  createTag: vi.fn(),
}));

vi.mock('../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri');
  return {
    ...actual,
    getAllTags: mocks.getAllTags,
    getTagsForEntry: mocks.getTagsForEntry,
    getEntryDatesByTag: mocks.getEntryDatesByTag,
    addTagToEntry: mocks.addTagToEntry,
    removeTagFromEntry: mocks.removeTagFromEntry,
    createTag: mocks.createTag,
  };
});

vi.mock('../../state/ui', () => ({
  setIsTagManagerOpen: vi.fn(),
  setIsSidebarCollapsed: vi.fn(),
}));

vi.mock('../../state/editorSession', () => ({
  editorSession: () => '7',
}));

import EntryTags from './EntryTags';
import { isEscapeClaimed } from '../../lib/escape-claim';

const WORK_TAG: Tag = { id: 1, name: 'Work', created_at: '2026-01-01T00:00:00Z' };
const CAREER_TAG: Tag = { id: 1, name: 'Career', created_at: '2026-01-01T00:00:00Z' };

describe('EntryTags', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTagsState();
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    mocks.getEntryDatesByTag.mockResolvedValue([]);
  });

  it('displays entry tags on mount', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);

    await waitFor(() => expect(screen.getByText('Work')).toBeInTheDocument());
  });

  it('updates tag badge name after rename without changing entry', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    await waitFor(() => expect(screen.getByText('Work')).toBeInTheDocument());

    // Simulate TagManager calling loadAllTags() after renameTag()
    mocks.getAllTags.mockResolvedValue([CAREER_TAG]);
    await loadAllTags();

    // RED before fix: still 'Work'. GREEN after fix: shows 'Career'.
    await waitFor(() => expect(screen.getByText('Career')).toBeInTheDocument());
    expect(screen.queryByText('Work')).not.toBeInTheDocument();
  });

  it('removes tag badge when tag is deleted and allTags refreshes', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    await waitFor(() => expect(screen.getByText('Work')).toBeInTheDocument());

    // Simulate tag deletion: allTags no longer contains the tag
    mocks.getAllTags.mockResolvedValue([]);
    await loadAllTags();

    // RED before fix: badge remains. GREEN after fix: badge disappears.
    await waitFor(() => expect(screen.queryByText('Work')).not.toBeInTheDocument());
  });

  const HOME_TAG: Tag = { id: 2, name: 'Home', created_at: '2026-01-01T00:00:00Z' };

  it('opens the tag manager from the footer and closes the picker', async () => {
    mocks.getTagsForEntry.mockResolvedValue([]);
    renderWithI18n(() => <EntryTags entryId={1} />);
    expect(screen.queryByRole('button', { name: 'Manage tags' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Manage tags' }));
    expect(setIsTagManagerOpen).toHaveBeenCalledWith(true);
    expect(screen.queryByRole('button', { name: 'Manage tags' })).toBeNull();
  });

  it('adds an existing tag from the dropdown', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG, HOME_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    mocks.addTagToEntry.mockResolvedValue(undefined);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    // Let the on-mount getTagsForEntry load settle before interacting, so its
    // setEntryTagIds([]) cannot race past the add below.
    await new Promise((r) => setTimeout(r, 0));
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));

    fireEvent.click(await screen.findByRole('button', { name: 'Home' }));

    expect(mocks.addTagToEntry).toHaveBeenCalledWith('7', 1, 2);
    await waitFor(() => expect(screen.getByText('Home')).toBeInTheDocument());
  });

  it('creates a new tag and attaches it to the entry', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    await loadAllTags();
    const created: Tag = { id: 5, name: 'Ideas', created_at: '2026-01-01T00:00:00Z' };
    mocks.createTag.mockResolvedValue(created);
    mocks.addTagToEntry.mockResolvedValue(undefined);
    mocks.getAllTags.mockResolvedValue([created]); // loadAllTags() after create

    renderWithI18n(() => <EntryTags entryId={1} />);
    await new Promise((r) => setTimeout(r, 0)); // settle initial load (see add-existing test)
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    fireEvent.input(await screen.findByPlaceholderText('New tag…'), {
      target: { value: 'Ideas' },
    });

    fireEvent.click(await screen.findByRole('button', { name: 'Create "Ideas"' }));

    await waitFor(() => expect(mocks.createTag).toHaveBeenCalledWith('7', 'Ideas'));
    expect(mocks.addTagToEntry).toHaveBeenCalledWith('7', 1, 5);
    await waitFor(() => expect(screen.getByText('Ideas')).toBeInTheDocument());
  });

  it('creates a tag when Enter is pressed in the input', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    await loadAllTags();
    const created: Tag = { id: 6, name: 'Xyz', created_at: '2026-01-01T00:00:00Z' };
    mocks.createTag.mockResolvedValue(created);
    mocks.addTagToEntry.mockResolvedValue(undefined);
    mocks.getAllTags.mockResolvedValue([created]);

    renderWithI18n(() => <EntryTags entryId={1} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    const input = await screen.findByPlaceholderText('New tag…');
    fireEvent.input(input, { target: { value: 'Xyz' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => expect(mocks.createTag).toHaveBeenCalledWith('7', 'Xyz'));
  });

  it('removes a tag from the entry', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    mocks.removeTagFromEntry.mockResolvedValue(undefined);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    await screen.findByText('Work');

    fireEvent.click(screen.getByRole('button', { name: 'Remove tag Work' }));

    expect(mocks.removeTagFromEntry).toHaveBeenCalledWith('7', 1, 1);
    await waitFor(() => expect(screen.queryByText('Work')).not.toBeInTheDocument());
  });

  it('closes the dropdown and clears the input on Escape', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    const input = await screen.findByPlaceholderText('New tag…');
    fireEvent.input(input, { target: { value: 'abc' } });
    fireEvent.keyDown(input, { key: 'Escape' });

    await waitFor(() => expect(screen.queryByPlaceholderText('New tag…')).not.toBeInTheDocument());
  });

  it('marks the Escape it handles as claimed before a later document listener sees it', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    const input = await screen.findByPlaceholderText('New tag…');

    // Added after render, like MainLayout's onMount handler: Solid's delegated keydown
    // listener on document is already registered, so it must run first.
    const seen: boolean[] = [];
    const globalListener = (e: KeyboardEvent) => {
      if (e.key === 'Escape') seen.push(isEscapeClaimed(e));
    };
    document.addEventListener('keydown', globalListener);
    try {
      input.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
      );
    } finally {
      document.removeEventListener('keydown', globalListener);
    }

    expect(seen).toEqual([true]);
    await waitFor(() => expect(screen.queryByPlaceholderText('New tag…')).not.toBeInTheDocument());
  });

  it('closes the dropdown when clicking outside (mousedown listener)', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    await screen.findByPlaceholderText('New tag…');

    fireEvent.mouseDown(document.body);

    await waitFor(() => expect(screen.queryByPlaceholderText('New tag…')).not.toBeInTheDocument());
  });

  it('toggles the tag filter and expands the sidebar when a tag badge is clicked', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    mocks.getEntryDatesByTag.mockResolvedValue(['2026-01-01']);
    await loadAllTags();

    renderWithI18n(() => <EntryTags entryId={1} />);
    await screen.findByText('Work');

    fireEvent.click(screen.getByRole('button', { name: 'Work' }));

    await waitFor(() => expect(activeTagFilter()?.id).toBe(1));
    expect(setIsSidebarCollapsed).toHaveBeenCalledWith(false);
  });

  it('refreshes the active filter dates after removing its tag from the entry', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
    mocks.removeTagFromEntry.mockResolvedValue(undefined);
    mocks.getEntryDatesByTag.mockResolvedValue(['2026-01-01', '2026-02-01']);
    await loadAllTags();
    await setTagFilter(WORK_TAG);
    expect(tagFilteredDates()).toEqual(['2026-01-01', '2026-02-01']);

    renderWithI18n(() => <EntryTags entryId={1} />);
    await screen.findByText('Work');

    mocks.getEntryDatesByTag.mockResolvedValue(['2026-02-01']);
    fireEvent.click(screen.getByRole('button', { name: 'Remove tag Work' }));

    await waitFor(() => expect(tagFilteredDates()).toEqual(['2026-02-01']));
    expect(activeTagFilter()?.id).toBe(WORK_TAG.id);
  });

  it('refreshes the active filter dates after adding its tag to the entry', async () => {
    mocks.getAllTags.mockResolvedValue([WORK_TAG, HOME_TAG]);
    mocks.getTagsForEntry.mockResolvedValue([]);
    mocks.addTagToEntry.mockResolvedValue(undefined);
    mocks.getEntryDatesByTag.mockResolvedValue([]);
    await loadAllTags();
    await setTagFilter(HOME_TAG);

    renderWithI18n(() => <EntryTags entryId={1} />);
    await new Promise((r) => setTimeout(r, 0)); // settle initial load (see add-existing test)

    mocks.getEntryDatesByTag.mockResolvedValue(['2026-03-01']);
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Home' }));

    await waitFor(() => expect(tagFilteredDates()).toEqual(['2026-03-01']));
    expect(mocks.getEntryDatesByTag).toHaveBeenLastCalledWith(HOME_TAG.id);
  });

  it('renders a sanitized error (no path leak) when loading entry tags fails', async () => {
    mocks.getAllTags.mockResolvedValue([]);
    mocks.getTagsForEntry.mockRejectedValue('failed to read /secret/path/diary.db');
    await loadAllTags();

    const { container } = renderWithI18n(() => <EntryTags entryId={1} />);

    await waitFor(() => {
      const err = container.querySelector('.text-error');
      expect(err).toBeInTheDocument();
      expect(err?.textContent).not.toContain('/secret/path');
    });
  });

  describe('when the entry is locked', () => {
    it('hides the add-tag button and the per-tag remove button', async () => {
      mocks.getAllTags.mockResolvedValue([WORK_TAG]);
      mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
      await loadAllTags();

      renderWithI18n(() => <EntryTags entryId={1} locked={true} />);
      await screen.findByText('Work');

      // The tag chip still renders (read-only), but its mutation controls are gone.
      expect(screen.queryByRole('button', { name: 'Add tag' })).toBeNull();
      expect(screen.queryByRole('button', { name: 'Remove tag Work' })).toBeNull();
    });

    it('still lets the tag name act as a filter (navigation, not an edit)', async () => {
      mocks.getAllTags.mockResolvedValue([WORK_TAG]);
      mocks.getTagsForEntry.mockResolvedValue([WORK_TAG]);
      mocks.getEntryDatesByTag.mockResolvedValue(['2026-01-01']);
      await loadAllTags();

      renderWithI18n(() => <EntryTags entryId={1} locked={true} />);
      await screen.findByText('Work');

      fireEvent.click(screen.getByRole('button', { name: 'Work' }));
      await waitFor(() => expect(activeTagFilter()?.id).toBe(1));
      // No tag mutation IPC was invoked.
      expect(mocks.addTagToEntry).not.toHaveBeenCalled();
      expect(mocks.removeTagFromEntry).not.toHaveBeenCalled();
    });
  });

  it('clears prior tags immediately on document replacement and still refreshes global tag list after navigation', async () => {
    let resolveSecondLoad!: (tags: (typeof WORK_TAG)[]) => void;
    let resolveCreate!: (tag: typeof WORK_TAG) => void;
    const NEW_TAG = { id: 99, name: 'Travel', created_at: '2026-01-01T00:00:00Z' };
    mocks.getAllTags.mockResolvedValue([WORK_TAG]);
    mocks.getTagsForEntry
      .mockResolvedValueOnce([WORK_TAG])
      .mockImplementationOnce(() => new Promise((r) => (resolveSecondLoad = r)));
    mocks.createTag.mockImplementationOnce(() => new Promise((r) => (resolveCreate = r)));
    await loadAllTags();

    const { createSignal, flush } = await import('solid-js');
    const [entryId, setEntryId] = createSignal(1);
    const [docGen, setDocGen] = createSignal(1);

    renderWithI18n(() => <EntryTags entryId={entryId()} documentGeneration={docGen()} />);
    await screen.findByText('Work');

    // Start creating a tag on entry 1
    fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    const input = await screen.findByPlaceholderText('New tag…');
    fireEvent.input(input, { target: { value: 'Travel' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    // Navigate to entry 2 BEFORE createTag or entry 2's getTagsForEntry resolves
    flush(() => {
      setEntryId(2);
      setDocGen(2);
    });

    // Prior entry's 'Work' tag must be cleared immediately while entry 2 is loading
    expect(screen.queryByText('Work')).toBeNull();

    // Complete entry 1's createTag after navigation: must refresh global tags for the same
    // session, but must NOT attach 'Travel' to entry 2!
    mocks.getAllTags.mockResolvedValue([WORK_TAG, NEW_TAG]);
    resolveCreate(NEW_TAG);
    resolveSecondLoad([]);

    await waitFor(() => expect(mocks.getAllTags).toHaveBeenCalledTimes(2));
    expect(mocks.addTagToEntry).not.toHaveBeenCalled();
    expect(screen.queryByText('Travel')).toBeNull();
  });
});
