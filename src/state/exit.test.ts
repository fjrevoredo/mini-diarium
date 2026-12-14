import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installExitHandler } from './exit';
import { editorDraining } from './editorSession';

const mocks = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: string }) => void>(),
  emit: vi.fn(async () => undefined),
  flush: vi.fn<() => Promise<void>>(),
}));
vi.mock('@tauri-apps/api/event', () => ({
  emit: mocks.emit,
  listen: async (name: string, handler: (event: { payload: string }) => void) => {
    mocks.handlers.set(name, handler);
    return () => mocks.handlers.delete(name);
  },
}));
vi.mock('./entries', () => ({ executeCleanupCallbacks: mocks.flush }));

describe('native exit handshake', () => {
  let dispose: () => void;
  const request = (payload: string) => mocks.handlers.get('flush-before-exit')!({ payload });
  const cancel = (payload: string) => mocks.handlers.get('exit-cancelled')!({ payload });

  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.flush.mockResolvedValue(undefined);
    dispose = await installExitHandler();
  });
  afterEach(async () => {
    dispose();
    await vi.waitFor(() => expect(editorDraining()).toBe(false));
  });

  it('holds input through the snapshot and ignores duplicate closes', async () => {
    request('1');
    request('1');
    await vi.waitFor(() => expect(mocks.emit).toHaveBeenCalledWith('editor-flushed-1', true));
    expect(mocks.flush).toHaveBeenCalledTimes(1);
    expect(document.documentElement.inert).toBe(true);
    expect(editorDraining()).toBe(true);
  });

  it('vetoes close after save failure and admits a fresh attempt', async () => {
    mocks.flush.mockRejectedValueOnce(new Error('save failed'));
    request('2');
    await vi.waitFor(() => expect(mocks.emit).toHaveBeenCalledWith('editor-flushed-2', false));
    expect(editorDraining()).toBe(false);
    request('3');
    await vi.waitFor(() => expect(mocks.emit).toHaveBeenCalledWith('editor-flushed-3', true));
  });

  it('reopens after timeout and ignores late completion and stale cancellation', async () => {
    let finish!: () => void;
    mocks.flush.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
    );
    request('4');
    cancel('4');
    await vi.waitFor(() => expect(editorDraining()).toBe(false));
    request('5');
    finish();
    cancel('4');
    await vi.waitFor(() => expect(mocks.emit).toHaveBeenCalledWith('editor-flushed-5', true));
    expect(mocks.emit).toHaveBeenCalledTimes(1);
    expect(editorDraining()).toBe(true);
  });
});
