import { describe, it, expect, vi, beforeEach } from 'vitest';

const mocks = vi.hoisted(() => ({
  getDailyHeadings: vi.fn(),
  setDailyHeadings: vi.fn(),
}));

vi.mock('../lib/tauri', async () => ({
  ...(await vi.importActual<typeof import('../lib/tauri')>('../lib/tauri')),
  ...mocks,
}));

import {
  dailyHeadings,
  dailyHeadingsStatus,
  loadDailyHeadings,
  resetTemplatesState,
  saveDailyHeadings,
} from './templates';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe('daily headings state', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetTemplatesState();
  });

  it('loads the list and clears it on a reset', async () => {
    mocks.getDailyHeadings.mockResolvedValue(['Private', 'Health']);
    expect(dailyHeadingsStatus()).toBe('loading');
    await loadDailyHeadings();
    expect(dailyHeadings()).toEqual(['Private', 'Health']);
    expect(dailyHeadingsStatus()).toBe('ready');

    resetTemplatesState();
    expect(dailyHeadings()).toEqual([]);
    expect(dailyHeadingsStatus()).toBe('loading');
  });

  it('drops a load reply from the previous session', async () => {
    const old = deferred<string[]>();
    mocks.getDailyHeadings.mockReturnValue(old.promise);
    const load = loadDailyHeadings();
    resetTemplatesState();
    old.resolve(['Old journal']);
    await load;
    expect(dailyHeadings()).toEqual([]);
    expect(dailyHeadingsStatus()).toBe('loading');
  });

  it('never rejects on a failed load and reports it as failed, not as an empty list', async () => {
    mocks.getDailyHeadings.mockRejectedValue('damaged');
    await expect(loadDailyHeadings()).resolves.toBeUndefined();
    expect(dailyHeadingsStatus()).toBe('failed');
  });

  it('runs two fast saves in order and keeps the last one', async () => {
    const first = deferred<string[]>();
    mocks.setDailyHeadings.mockReturnValueOnce(first.promise).mockResolvedValueOnce(['B']);
    const a = saveDailyHeadings('1', ['A']);
    const b = saveDailyHeadings('1', ['B']);
    await Promise.resolve();
    expect(mocks.setDailyHeadings).toHaveBeenCalledTimes(1);

    first.resolve(['A']);
    await Promise.all([a, b]);
    expect(mocks.setDailyHeadings.mock.calls).toEqual([
      ['1', ['A']],
      ['1', ['B']],
    ]);
    expect(dailyHeadings()).toEqual(['B']);
  });

  it('keeps the last stored list when a save fails, and the next save still runs', async () => {
    mocks.setDailyHeadings.mockResolvedValueOnce(['A']);
    await saveDailyHeadings('1', ['A']);
    mocks.setDailyHeadings.mockRejectedValueOnce('disk full');
    await expect(saveDailyHeadings('1', ['B'])).rejects.toBe('disk full');
    expect(dailyHeadings()).toEqual(['A']);

    mocks.setDailyHeadings.mockResolvedValueOnce(['C']);
    await saveDailyHeadings('1', ['C']);
    expect(dailyHeadings()).toEqual(['C']);
  });

  it.each(['success', 'failure'])('drops the %s of a save from an old session', async (result) => {
    const pending = deferred<string[]>();
    mocks.setDailyHeadings.mockReturnValueOnce(pending.promise);
    const save = saveDailyHeadings('1', ['Old']);
    await Promise.resolve();
    const queued = saveDailyHeadings('1', ['Old 2']);
    resetTemplatesState();
    if (result === 'success') pending.resolve(['Old']);
    else pending.reject('Journal session changed');

    await expect(save).resolves.toBeUndefined();
    await expect(queued).resolves.toBeUndefined();
    expect(mocks.setDailyHeadings).toHaveBeenCalledTimes(1);
    expect(dailyHeadings()).toEqual([]);
  });

  it('does not let a load that started before a save overwrite the saved list', async () => {
    const load = deferred<string[]>();
    mocks.getDailyHeadings.mockReturnValue(load.promise);
    mocks.setDailyHeadings.mockResolvedValue(['New']);
    const loading = loadDailyHeadings();
    await saveDailyHeadings('1', ['New']);
    load.resolve(['Old']);
    await loading;
    expect(dailyHeadings()).toEqual(['New']);
    expect(dailyHeadingsStatus()).toBe('ready');
  });
});
