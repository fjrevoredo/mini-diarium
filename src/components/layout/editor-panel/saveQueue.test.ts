import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { revisions, serialized, retryBusy } from './saveQueue';

let session = '1';
vi.mock('../../../state/editorSession', () => ({ editorSession: () => session }));
beforeEach(() => {
  session = '1';
});
afterEach(() => {
  vi.useRealTimers();
});

it('does not rewrite a clean hydration or an already durable revision', async () => {
  const owner = revisions();
  const write = vi.fn(async () => 'saved' as const);
  await owner.submit(session, write);
  expect(write).not.toHaveBeenCalled();
  owner.edit();
  await owner.submit(session, write);
  await owner.submit(session, write);
  expect(write).toHaveBeenCalledOnce();
  expect(owner.dirty()).toBe(false);
});

it('orders undo behind a held write and keeps both owned snapshots', async () => {
  const owner = revisions();
  const events: string[] = [];
  let release!: () => void;
  const held = new Promise<void>((r) => {
    release = r;
  });
  owner.edit();
  const first = owner.submit(session, async () => {
    events.push('edited');
    await held;
    return 'saved';
  });
  const duplicate = owner.submit(session, async () => {
    throw new Error('duplicate');
  });
  expect(duplicate).toBe(first);
  owner.edit();
  const undo = owner.submit(session, async () => {
    events.push('original');
    return 'saved';
  });
  await Promise.resolve();
  expect(events).toEqual(['edited']);
  release();
  await expect(first).resolves.toBe('saved');
  await expect(undo).resolves.toBe('saved');
  expect(events).toEqual(['edited', 'original']);
  expect(owner.dirty()).toBe(false);
});

it('a protected clear cannot supersede the queued text or claim durability', async () => {
  const owner = revisions();
  const saved = vi.fn(async () => 'saved' as const);
  owner.edit();
  const text = owner.submit(session, saved);
  owner.edit();
  const clear = owner.submit(session, async () => 'protected');
  await expect(text).resolves.toBe('saved');
  await expect(clear).resolves.toBe('protected');
  expect(saved).toHaveBeenCalledOnce();
  expect(owner.dirty()).toBe(true);
});

it('keeps failures dirty, never retries a permanent failure and permits a manual retry', async () => {
  const owner = revisions();
  owner.edit();
  const write = vi.fn().mockRejectedValueOnce(new Error('Entry locked')).mockResolvedValue('saved');
  await expect(owner.submit(session, write)).resolves.toBe('failed');
  expect(write).toHaveBeenCalledOnce();
  expect(owner.dirty()).toBe(true);
  await expect(owner.submit(session, write)).resolves.toBe('saved');
  expect(owner.dirty()).toBe(false);
});

it('bounds contention retries and stops immediately on a session change', async () => {
  vi.useFakeTimers();
  const owner = revisions();
  owner.edit();
  const busy = vi.fn().mockRejectedValue(new Error('database is locked'));
  const failed = owner.submit(session, busy);
  await vi.runAllTimersAsync();
  await expect(failed).resolves.toBe('failed');
  expect(busy).toHaveBeenCalledTimes(3);
  const stale = owner.submit(session, busy);
  await vi.advanceTimersByTimeAsync(1);
  session = '2';
  await vi.runAllTimersAsync();
  await expect(stale).resolves.toBe('stale');
  expect(busy).toHaveBeenCalledTimes(4);
});

it('queues pending creation before a second writer even after a busy retry', async () => {
  vi.useFakeTimers();
  const create = vi.fn().mockRejectedValueOnce(new Error('SQLITE_BUSY')).mockResolvedValue(1);
  const first = serialized(session, () => retryBusy(session, create));
  const next = vi.fn(async () => true);
  const second = serialized(session, next);
  await vi.advanceTimersByTimeAsync(99);
  expect(next).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  await expect(first).resolves.toBe(1);
  await expect(second).resolves.toBe(true);
  expect(create).toHaveBeenCalledTimes(2);
});
