import { revisions } from '../components/layout/editor-panel/saveQueue';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, expect, it, vi } from 'vitest';
import {
  bootstrapEditorSession,
  captureEditorSession,
  drainEditor,
  editorDraining,
  editorSession,
  invalidateEditorSession,
  reconcileRestore,
} from './editorSession';

const ipc = vi.mocked(invoke);
beforeEach(async () => {
  invalidateEditorSession();
  ipc.mockReset().mockResolvedValueOnce('1');
  await bootstrapEditorSession();
});

it.each([
  { name: 'unchanged connection on early error', after: '1', success: false, refreshes: 0 },
  { name: 'reopened rollback', after: '2', success: false, refreshes: 1 },
  { name: 'committed replacement', after: '3', success: true, refreshes: 1 },
  { name: 'failed rollback', after: null, success: false, refreshes: 0 },
])('reconciles $name', async ({ after, success, refreshes }) => {
  ipc.mockResolvedValueOnce(after);
  const refresh = vi.fn(async () => {
    expect(editorSession()).toBeNull();
  });
  const locked = vi.fn();
  const result = reconcileRestore(
    async () => {
      expect(() => captureEditorSession()).toThrow();
      if (!success) throw new Error('restore failed');
      return 'committed';
    },
    refresh,
    locked,
  );
  if (success) await expect(result).resolves.toBe('committed');
  else await expect(result).rejects.toThrow('restore failed');
  expect(editorSession()).toBe(after);
  expect(refresh).toHaveBeenCalledTimes(refreshes);
  expect(locked).toHaveBeenCalledTimes(after === null ? 1 : 0);
});

it('blocks edits if rehydration fails after a committed restore', async () => {
  ipc.mockResolvedValueOnce('2');
  const locked = vi.fn();
  await expect(
    reconcileRestore(
      async () => true,
      async () => {
        throw new Error('reload failed');
      },
      locked,
    ),
  ).resolves.toBe(true);
  expect(editorSession()).toBeNull();
  expect(ipc).toHaveBeenLastCalledWith('lock_diary');
  expect(locked).toHaveBeenCalledOnce();
});

it.each([
  { name: 'committed restore, failed session read', success: true, readFails: true },
  { name: 'failed restore, failed session read', success: false, readFails: true },
  { name: 'committed restore, failed refresh', success: true, readFails: false },
])('keeps the $name result when the fallback lock also fails', async ({ success, readFails }) => {
  if (readFails) ipc.mockRejectedValueOnce(new Error('session read failed'));
  else ipc.mockResolvedValueOnce('2');
  ipc.mockRejectedValueOnce(new Error('native lock failed'));
  const lost = vi.fn();
  const result = reconcileRestore(
    async () => {
      if (!success) throw new Error('restore failed');
      return 'committed';
    },
    async () => {
      throw new Error('reload failed');
    },
    lost,
  );
  if (success) await expect(result).resolves.toBe('committed');
  else await expect(result).rejects.toThrow('restore failed');
  expect(ipc).toHaveBeenLastCalledWith('lock_diary');
  // Not locked: the caller must enter lock-failed, never the unlock screen.
  expect(lost).toHaveBeenCalledExactlyOnceWith(false);
  expect(editorSession()).toBeNull();
});

it('does not report a failed fallback lock for a superseded restore', async () => {
  ipc.mockRejectedValueOnce(new Error('session read failed'));
  let failLock!: (e: Error) => void;
  ipc.mockReturnValueOnce(
    new Promise((_, reject) => {
      failLock = reject;
    }),
  );
  const lost = vi.fn();
  const result = reconcileRestore(async () => true, vi.fn(), lost);
  await vi.waitFor(() => expect(ipc).toHaveBeenLastCalledWith('lock_diary'));
  invalidateEditorSession();
  failLock(new Error('native lock failed'));
  await expect(result).resolves.toBe(true);
  expect(lost).not.toHaveBeenCalled();
});

it('does not re-enable an editor after a concurrent lock', async () => {
  ipc.mockResolvedValueOnce('2');
  await reconcileRestore(
    async () => true,
    async () => invalidateEditorSession(),
    vi.fn(),
  );
  expect(editorSession()).toBeNull();
});

it('rejects overlapping transitions and releases admission on failure', async () => {
  await expect(
    drainEditor(async () => {
      expect(editorDraining()).toBe(true);
      await expect(drainEditor(async () => true)).rejects.toThrow('already in progress');
      throw new Error('flush failed');
    }),
  ).rejects.toThrow('flush failed');
  expect(editorDraining()).toBe(false);
});

it('discards held and queued saves when restore replaces the connection', async () => {
  const previous = captureEditorSession();
  const old = revisions();
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const queuedWrite = vi.fn(async () => 'saved' as const);
  const write = vi.fn(async () => {
    await held;
    return 'saved' as const;
  });
  old.edit();
  const first = old.submit(previous, write);
  await Promise.resolve();
  expect(write).toHaveBeenCalledOnce();
  old.edit();
  const queued = old.submit(previous, queuedWrite);
  ipc.mockResolvedValueOnce('2');
  const refresh = vi.fn(async () => undefined);
  await reconcileRestore(async () => true, refresh, vi.fn());
  expect(refresh).toHaveBeenCalledOnce();
  const current = revisions();
  current.edit();
  await expect(current.submit(captureEditorSession(), async () => 'saved')).resolves.toBe('saved');
  release();
  await expect(Promise.all([first, queued])).resolves.toEqual(['stale', 'stale']);
  expect(queuedWrite).not.toHaveBeenCalled();
  expect(current.dirty()).toBe(false);
});

it.each([true, false])(
  'closes the native connection when bootstrap fails (lock success %s)',
  async (success) => {
    ipc.mockRejectedValueOnce(new Error('session read failed'));
    if (success) ipc.mockResolvedValueOnce(undefined);
    else ipc.mockRejectedValueOnce(new Error('lock failed'));
    const failed = vi.fn();
    await expect(bootstrapEditorSession(failed)).rejects.toThrow('session read failed');
    expect(ipc).toHaveBeenLastCalledWith('lock_diary');
    expect(failed).toHaveBeenCalledWith(success);
    expect(editorSession()).toBeNull();
  },
);

it('does not close a newer connection when a superseded bootstrap fails', async () => {
  let fail!: (e: Error) => void;
  ipc
    .mockReturnValueOnce(
      new Promise((_, reject) => {
        fail = reject;
      }),
    )
    .mockResolvedValueOnce('2');
  const old = bootstrapEditorSession();
  await bootstrapEditorSession();
  fail(new Error('stale'));
  await expect(old).rejects.toThrow('stale');
  expect(editorSession()).toBe('2');
  expect(ipc).not.toHaveBeenCalledWith('lock_diary');
});
