import { describe, it, expect, vi, beforeEach } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { getDailyHeadings, setDailyHeadings } from './templates';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);

describe('daily headings command wrappers (IPC contract)', () => {
  beforeEach(() => vi.clearAllMocks());

  it('getDailyHeadings → get_daily_headings and passes the list through', async () => {
    mockInvoke.mockResolvedValue(['Private', 'Health']);
    await expect(getDailyHeadings()).resolves.toEqual(['Private', 'Health']);
    expect(mockInvoke).toHaveBeenCalledWith('get_daily_headings');
  });

  it('setDailyHeadings → set_daily_headings { session, headings } and returns the stored list', async () => {
    mockInvoke.mockResolvedValue(['Health']);
    await expect(setDailyHeadings('91', [' Health '])).resolves.toEqual(['Health']);
    expect(mockInvoke).toHaveBeenCalledWith('set_daily_headings', {
      session: '91',
      headings: [' Health '],
    });
  });
});
