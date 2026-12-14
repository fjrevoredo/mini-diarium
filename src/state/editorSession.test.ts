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
