import { beforeEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor, within } from '@solidjs/testing-library';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import { activeTagFilter, resetTagsState, setTagFilter } from '../../state/tags';
import type { Tag } from '../../lib/tauri';

const mocks = vi.hoisted(() => ({
  getAllTags: vi.fn(),
  getEntryDatesByTag: vi.fn(),
  renameTag: vi.fn(),
  deleteTag: vi.fn(),
}));

vi.mock('../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri');
  return { ...actual, ...mocks };
});

vi.mock('../../state/editorSession', () => ({
  editorSession: () => '7',
}));

import TagManager from './TagManager';

const WORK: Tag = { id: 1, name: 'Work', created_at: '2026-01-01T00:00:00Z' };
const HOME: Tag = { id: 2, name: 'Home', created_at: '2026-01-01T00:00:00Z' };

/** Opens Tag Manager over a backend that holds `tags`. */
async function openWith(tags: Tag[]) {
  let stored = tags;
  mocks.getAllTags.mockImplementation(async () => stored);
  mocks.deleteTag.mockImplementation(async (_session: string, id: number) => {
    stored = stored.filter((tag) => tag.id !== id);
  });
  mocks.renameTag.mockImplementation(async (_session: string, id: number, name: string) => {
    stored = stored.map((tag) => (tag.id === id ? { ...tag, name } : tag));
  });
  renderWithI18n(() => <TagManager isOpen={true} onClose={() => {}} />);
  await waitFor(() => expect(screen.getByText(tags[0].name)).toBeInTheDocument());
}

describe('TagManager', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetTagsState();
    mocks.getEntryDatesByTag.mockResolvedValue([]);
  });

  it('deletes only the tag that the button names', async () => {
    await openWith([WORK, HOME]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete tag Home' }));

    await waitFor(() => expect(screen.queryByText('Home')).not.toBeInTheDocument());
    expect(mocks.deleteTag).toHaveBeenCalledExactlyOnceWith('7', HOME.id);
    expect(screen.getByText('Work')).toBeInTheDocument();
  });

  it('clears the tag filter when its tag is deleted', async () => {
    await openWith([WORK, HOME]);
    await setTagFilter(WORK);
    await waitFor(() => expect(activeTagFilter()?.id).toBe(WORK.id));

    fireEvent.click(screen.getByRole('button', { name: 'Delete tag Work' }));

    await waitFor(() => expect(activeTagFilter()).toBeNull());
  });

  it('keeps the tag and shows an error when the delete fails', async () => {
    await openWith([WORK]);
    mocks.deleteTag.mockRejectedValue('Journal session changed');

    fireEvent.click(screen.getByRole('button', { name: 'Delete tag Work' }));

    await waitFor(() =>
      expect(
        screen.getByText('The journal was locked or changed in the meantime. Try again.'),
      ).toBeInTheDocument(),
    );
    expect(screen.getByText('Work')).toBeInTheDocument();
  });

  it('renames a tag', async () => {
    await openWith([WORK]);

    fireEvent.click(screen.getByRole('button', { name: 'Rename' }));
    await waitFor(() => expect(screen.getByRole('textbox')).toBeInTheDocument());
    const row = within(screen.getByRole('listitem'));
    fireEvent.input(row.getByRole('textbox'), { target: { value: 'Career' } });
    fireEvent.click(row.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(screen.getByText('Career')).toBeInTheDocument());
    expect(mocks.renameTag).toHaveBeenCalledExactlyOnceWith('7', WORK.id, 'Career');
  });
});
