import { createRoot, createSignal, flush } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createAsyncValue } from './createAsyncValue';

describe('createAsyncValue', () => {
  it('keeps the newest result and ignores a stale response', async () => {
    const pending = new Map<number, (value: string) => void>();
    const load = vi.fn(
      (key: number) => new Promise<string>((resolve) => pending.set(key, resolve)),
    );
    const state = createRoot((dispose) => {
      const [key, setKey] = createSignal(1);
      return { result: createAsyncValue(key, load), setKey, dispose };
    });
    flush();
    await vi.waitFor(() => expect(pending.has(1)).toBe(true));
    state.setKey(2);
    flush();
    await vi.waitFor(() => expect(pending.has(2)).toBe(true));
    pending.get(2)!('new');
    await vi.waitFor(() => expect(state.result.value()).toBe('new'));
    pending.get(1)!('old');
    // Let the promise chain process the obsolete result before asserting.
    await new Promise((resolve) => setTimeout(resolve, 0));
    flush();
    expect(state.result.value()).toBe('new');
    expect(state.result.loading()).toBe(false);
    state.dispose();
  });

  it('ignores a result that arrives after its owner is disposed', async () => {
    let resolve!: (value: string) => void;
    const state = createRoot((dispose) => ({
      result: createAsyncValue(
        () => 1,
        () =>
          new Promise<string>((done) => {
            resolve = done;
          }),
      ),
      dispose,
    }));
    flush();
    await vi.waitFor(() => expect(resolve).toBeTypeOf('function'));
    state.dispose();
    resolve('late');
    await new Promise((done) => setTimeout(done, 0));
    flush();
    expect(state.result.value()).toBeUndefined();
  });

  it('reports a rejected load without throwing, and recovers on the next load', async () => {
    const failure = new Error('load failed');
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
    const load = vi.fn((key: number) =>
      key === 2 ? Promise.reject(failure) : Promise.resolve(`value ${key}`),
    );
    const state = createRoot((dispose) => {
      const [key, setKey] = createSignal(1);
      return { result: createAsyncValue(key, load), setKey, dispose };
    });
    flush();
    await vi.waitFor(() => expect(state.result.value()).toBe('value 1'));

    state.setKey(2);
    flush();
    await vi.waitFor(() => expect(state.result.error()).toBe(failure));
    expect(state.result.value()).toBe('value 1');
    expect(state.result.loading()).toBe(false);

    state.setKey(3);
    flush();
    await vi.waitFor(() => expect(state.result.value()).toBe('value 3'));
    expect(state.result.error()).toBeUndefined();
    state.dispose();
    consoleError.mockRestore();
  });
});
