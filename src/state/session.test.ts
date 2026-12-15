import { describe, it, expect, vi, beforeEach } from 'vitest';

const mocks = vi.hoisted(() => ({
  getDailyHeadings: vi.fn(),
  getAllTags: vi.fn(async () => []),
  getAllEntryDates: vi.fn(async () => []),
  readEditorSession: vi.fn(),
  lockJournal: vi.fn(async () => undefined),
}));

vi.mock('../lib/tauri', async () => ({
  ...(await vi.importActual<typeof import('../lib/tauri')>('../lib/tauri')),
  getDailyHeadings: mocks.getDailyHeadings,
  getAllTags: mocks.getAllTags,
  getAllEntryDates: mocks.getAllEntryDates,
}));
vi.mock('../lib/tauri/entries', async () => ({
  ...(await vi.importActual<typeof import('../lib/tauri/entries')>('../lib/tauri/entries')),
  readEditorSession: mocks.readEditorSession,
}));
vi.mock('../lib/tauri/auth', async () => ({
  ...(await vi.importActual<typeof import('../lib/tauri/auth')>('../lib/tauri/auth')),
  lockJournal: mocks.lockJournal,
}));

import { refreshAfterRestore } from './session';
import { bootstrapEditorSession, editorSession, reconcileRestore } from './editorSession';
import { dailyHeadings, dailyHeadingsStatus, loadDailyHeadings } from './templates';

async function restore(lost = vi.fn()) {
  mocks.readEditorSession.mockResolvedValueOnce('1');
  await bootstrapEditorSession();
  mocks.readEditorSession.mockResolvedValueOnce('2');
  await reconcileRestore(async () => undefined, refreshAfterRestore, lost);
  return lost;
}

describe('daily headings after a whole-journal restore', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.getDailyHeadings.mockResolvedValue(['Before']);
    await loadDailyHeadings();
  });

  it('loads the list of the restored journal', async () => {
    mocks.getDailyHeadings.mockResolvedValue(['Restored']);
    await restore();
    expect(dailyHeadings()).toEqual(['Restored']);
  });

  it('keeps the journal unlocked when the load fails', async () => {
    mocks.getDailyHeadings.mockRejectedValue('damaged');
    const lost = await restore();
    expect(lost).not.toHaveBeenCalled();
    expect(mocks.lockJournal).not.toHaveBeenCalled();
    expect(editorSession()).toBe('2');
    expect(dailyHeadings()).toEqual([]);
    expect(dailyHeadingsStatus()).toBe('failed');
  });
});
