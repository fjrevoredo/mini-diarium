import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flush } from 'solid-js';
import { mockTauriBarrel } from '../test/mock-tauri';

const mocks = vi.hoisted(() => ({
  cancelJob: vi.fn(async () => undefined),
  getJobProgress: vi.fn(),
  switchJournal: vi.fn(async () => undefined),
  lockJournal: vi.fn(async () => undefined),
  unlockJournal: vi.fn(async () => undefined),
  draining: false,
  session: null as string | null,
}));

vi.mock('../lib/tauri', () =>
  mockTauriBarrel({
    cancelJob: mocks.cancelJob,
    getJobProgress: mocks.getJobProgress,
    switchJournal: mocks.switchJournal,
    lockJournal: mocks.lockJournal,
    unlockJournal: mocks.unlockJournal,
    cancelSearch: async () => undefined,
  }),
);
vi.mock('./editorSession', async (original) => ({
  ...(await original<typeof import('./editorSession')>()),
  captureEditorSession: () => '7',
  bootstrapEditorSession: async () => undefined,
  editorDraining: () => mocks.draining,
  editorSession: () => mocks.session,
}));

import {
  cancelJobByUser,
  cancelJobForTransition,
  clearInterruptedJob,
  interruptedJob,
  JOB_CANCELLED,
  jobProgress,
  runJob,
} from './jobs';
import { registerCleanupCallback } from './entries';
import { switchJournal } from './journals';
import { lockJournal, unlockJournal } from './auth';
import type { JobRef } from '../lib/tauri';

/** A job that runs until the backend gets its cancel. */
function heldJob() {
  let fail!: (reason: unknown) => void;
  const result = runJob(
    'import',
    (_job: JobRef) => new Promise<void>((_, reject) => (fail = reject)),
  );
  mocks.cancelJob.mockImplementation(async () => {
    fail(JOB_CANCELLED);
    return undefined;
  });
  return result;
}

describe('state/jobs', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.draining = false;
    mocks.session = null;
    mocks.cancelJob.mockResolvedValue(undefined);
    mocks.getJobProgress.mockResolvedValue(null);
    clearInterruptedJob();
    flush();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('passes a new ID and the session, and returns the result', async () => {
    const seen: JobRef[] = [];
    const run = () =>
      runJob('import', async (job) => {
        seen.push(job);
        return 'done';
      });
    await expect(run()).resolves.toBe('done');
    await run();
    expect(seen[0].session).toBe('7');
    expect(seen[0].jobId).not.toBe(seen[1].jobId);
  });

  it('does not start while a journal transition drains the editor', async () => {
    mocks.draining = true;
    const start = vi.fn();
    await expect(runJob('import', start)).rejects.toThrow(JOB_CANCELLED);
    expect(start).not.toHaveBeenCalled();
  });

  it('reports a job that a transition cancelled, but not one that the user cancelled', async () => {
    const byUser = heldJob();
    cancelJobByUser();
    await expect(byUser).rejects.toBe(JOB_CANCELLED);
    flush();
    expect(interruptedJob()).toBeNull();

    const byLock = heldJob();
    cancelJobForTransition();
    await expect(byLock).rejects.toBe(JOB_CANCELLED);
    flush();
    expect(interruptedJob()).toBe('import');
  });

  it('does not report a job that ends after the next unlock', async () => {
    const job = heldJob();
    mocks.session = '8';
    cancelJobForTransition();
    await expect(job).rejects.toBe(JOB_CANCELLED);
    flush();
    expect(interruptedJob()).toBeNull();
  });

  it('does not report another error as an interruption', async () => {
    await expect(runJob('import', () => Promise.reject('broken file'))).rejects.toBe('broken file');
    flush();
    expect(interruptedJob()).toBeNull();
  });

  it('publishes progress only while the job runs', async () => {
    vi.useFakeTimers();
    const progress = { bytes_read: 1, bytes_total: 2, entries_done: 3, entries_total: 0 };
    mocks.getJobProgress.mockResolvedValue(progress);
    let finish!: () => void;
    const job = runJob('import', () => new Promise<void>((resolve) => (finish = resolve)));
    await vi.advanceTimersByTimeAsync(300);
    flush();
    expect(jobProgress()).toEqual(progress);
    finish();
    await job;
    mocks.getJobProgress.mockClear();
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.getJobProgress).not.toHaveBeenCalled();
  });

  it('cancels before the editor is saved, on a switch and on a lock', async () => {
    const cleanup = vi.fn();
    const unregister = registerCleanupCallback(cleanup);
    try {
      const first = heldJob();
      first.catch(() => undefined);
      await switchJournal('other');
      expect(mocks.cancelJob).toHaveBeenCalledBefore(cleanup);
      await expect(first).rejects.toBe(JOB_CANCELLED);

      await unlockJournal('pw');
      mocks.cancelJob.mockClear();
      cleanup.mockClear();
      const second = heldJob();
      second.catch(() => undefined);
      await lockJournal();
      expect(mocks.cancelJob).toHaveBeenCalledBefore(cleanup);
      await expect(second).rejects.toBe(JOB_CANCELLED);
      flush();
      expect(interruptedJob()).toBe('import');
    } finally {
      unregister();
    }
  });
});
