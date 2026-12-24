import { invoke } from '@tauri-apps/api/core';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { flush } from 'solid-js';
import { mockTauriBarrel } from '../test/mock-tauri';
import { mapTauriError } from '../lib/errors';

// This suite covers auth flows NOT exercised by auth-session-boundary.test.ts:
// createJournal / unlockJournal / unlockWithKeypair (success + sanitized failure
// with backend-before-state ordering), lockJournal's animation-timed transition
// and error revert, setupAuthEventListeners registration, and the refreshAuthState
// no-journal / unlocked / error branches.

const mocks = vi.hoisted(() => ({
  activeJournalId: vi.fn<() => string | null>(() => null),
  unlockJournalAuto: vi.fn(async () => undefined),
  journalFileState: vi.fn(),
  isJournalUnlocked: vi.fn(),
  createJournal: vi.fn(),
  unlockJournal: vi.fn(),
  unlockJournalWithKeypair: vi.fn(),
  lockJournal: vi.fn(),
  cancelSearch: vi.fn(async () => undefined),
  getAllEntryDates: vi.fn(),
  getAllTags: vi.fn(),
  loadJournals: vi.fn(),
  listen: vi.fn(),
  emit: vi.fn(async () => undefined),
}));

vi.mock('../lib/tauri', () =>
  mockTauriBarrel({
    journalFileState: mocks.journalFileState,
    unlockJournalAuto: mocks.unlockJournalAuto,
    isJournalUnlocked: mocks.isJournalUnlocked,
    createJournal: mocks.createJournal,
    unlockJournal: mocks.unlockJournal,
    unlockJournalWithKeypair: mocks.unlockJournalWithKeypair,
    lockJournal: mocks.lockJournal,
    cancelSearch: mocks.cancelSearch,
    getAllEntryDates: mocks.getAllEntryDates,
    getAllTags: mocks.getAllTags,
  }),
);

vi.mock('./journals', () => ({
  loadJournals: mocks.loadJournals,
  activeJournalId: mocks.activeJournalId,
  journals: () => [{ id: 'local', auto_protected: true }],
}));

vi.mock('@tauri-apps/api/event', () => ({ listen: mocks.listen, emit: mocks.emit }));

import {
  authState,
  error,
  createJournal,
  unlockJournal,
  unlockWithKeypair,
  lockJournal,
  refreshAuthState,
  createJournalHere,
  setupAuthEventListeners,
  goToJournalPicker,
  resetAuthTransientState,
  initializeAuth,
  lockNotice,
  sessionLost,
} from './auth';
import { entryDates, refreshEntryMembership, registerCleanupCallback } from './entries';
import { resetSessionState } from './session';

describe('state/auth', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.getAllEntryDates.mockResolvedValue([]);
    mocks.getAllTags.mockResolvedValue([]);
    mocks.loadJournals.mockResolvedValue(undefined);
    resetSessionState();
    resetAuthTransientState();
    goToJournalPicker(); // known baseline: 'journal-select'
  });

  it('createJournal unlocks the session and hydrates dates AFTER the backend call', async () => {
    const order: string[] = [];
    mocks.createJournal.mockImplementation(async () => {
      order.push('backend');
    });
    mocks.getAllEntryDates.mockImplementation(async () => {
      order.push('dates');
      return ['2024-01-15'];
    });

    await createJournal('pw');

    expect(mocks.createJournal).toHaveBeenCalledWith('pw');
    expect(authState()).toBe('unlocked');
    expect(entryDates()).toEqual(['2024-01-15']);
    expect(order).toEqual(['backend', 'dates']);
  });

  it('createJournal surfaces a sanitized error and does not unlock on failure', async () => {
    const raw = 'failed to write /secret/path/diary.db';
    mocks.createJournal.mockRejectedValue(raw);

    await expect(createJournal('pw')).rejects.toThrow();

    expect(authState()).not.toBe('unlocked');
    expect(mocks.getAllEntryDates).not.toHaveBeenCalled();
    expect(error()).toBe(mapTauriError(raw));
    expect(error()).not.toContain('/secret/path');
  });

  it('unlockJournal unlocks and hydrates dates AFTER the backend call', async () => {
    const order: string[] = [];
    mocks.unlockJournal.mockImplementation(async () => {
      order.push('backend');
    });
    mocks.getAllEntryDates.mockImplementation(async () => {
      order.push('dates');
      return ['2024-02-02'];
    });

    await unlockJournal('pw');

    expect(mocks.unlockJournal).toHaveBeenCalledWith('pw');
    expect(authState()).toBe('unlocked');
    expect(entryDates()).toEqual(['2024-02-02']);
    expect(order).toEqual(['backend', 'dates']);
  });

  it.each(['reset', 'refresh'])(
    'ignores a delayed unlock calendar read after %s',
    async (action) => {
      let finish!: (dates: string[]) => void;
      mocks.unlockJournal.mockResolvedValue(undefined);
      mocks.getAllEntryDates.mockReturnValueOnce(
        new Promise((resolve) => {
          finish = resolve;
        }),
      );
      const pending = unlockJournal('pw');
      await vi.waitFor(() => expect(mocks.getAllEntryDates).toHaveBeenCalledOnce());
      if (action === 'reset') resetSessionState();
      else {
        mocks.getAllEntryDates.mockResolvedValueOnce(['2026-03-05']);
        await refreshEntryMembership();
      }
      finish(['2026-03-04']);
      await pending;
      expect(entryDates()).toEqual(action === 'reset' ? [] : ['2026-03-05']);
      expect(mocks.getAllTags).toHaveBeenCalledOnce();
    },
  );

  it('unlockJournal gates state changes behind a successful backend unlock', async () => {
    mocks.unlockJournal.mockRejectedValue('wrong password');

    await expect(unlockJournal('bad')).rejects.toThrow();

    expect(authState()).toBe('journal-select');
    expect(mocks.getAllEntryDates).not.toHaveBeenCalled();
    expect(error()).toBe(mapTauriError('wrong password'));
  });

  it('unlockWithKeypair unlocks with the key path', async () => {
    mocks.unlockJournalWithKeypair.mockResolvedValue(undefined);
    mocks.getAllEntryDates.mockResolvedValue(['2024-03-03']);

    await unlockWithKeypair('/key');

    expect(mocks.unlockJournalWithKeypair).toHaveBeenCalledWith('/key');
    expect(authState()).toBe('unlocked');
    expect(entryDates()).toEqual(['2024-03-03']);
  });

  it('unlockWithKeypair surfaces a sanitized error and does not unlock on failure', async () => {
    mocks.unlockJournalWithKeypair.mockRejectedValue('failed to read key file');

    await expect(unlockWithKeypair('/bad')).rejects.toThrow();

    expect(authState()).toBe('journal-select');
    expect(error()).toBe(mapTauriError('failed to read key file'));
  });

  describe('lockJournal', () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it('aborts manual locking on cleanup failure but always requests unattended locking', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      vi.useFakeTimers();
      mocks.lockJournal.mockResolvedValue(undefined);
      const cleanup = vi.fn(async () => {
        throw new Error('save failed');
      });
      const unregister = registerCleanupCallback(cleanup);
      try {
        await expect(lockJournal()).rejects.toThrow();
        expect(mocks.cancelSearch).toHaveBeenCalledBefore(cleanup);
        expect(mocks.lockJournal).not.toHaveBeenCalled();
        expect(authState()).toBe('unlocked');
        const result = lockJournal('unattended');
        await vi.advanceTimersByTimeAsync(700);
        await result;
        flush();
        expect(mocks.lockJournal).toHaveBeenCalledTimes(1);
        expect(lockNotice()).toBe('save-unconfirmed');
      } finally {
        unregister();
      }
    });

    it('bounds a stalled manual flush after escalation without claiming confirmation', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      vi.useFakeTimers();
      let confirm!: () => void;
      mocks.lockJournal.mockReturnValueOnce(
        new Promise<void>((resolve) => {
          confirm = resolve;
        }),
      );
      const unregister = registerCleanupCallback(() => new Promise<void>(() => {}));
      try {
        const manual = lockJournal();
        expect(lockJournal('unattended')).toBe(manual);
        await vi.advanceTimersByTimeAsync(999);
        expect(mocks.lockJournal).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(1);
        expect(mocks.lockJournal).toHaveBeenCalledTimes(1);
        expect(authState()).toBe('locking');
        confirm();
        await manual;
        expect(authState()).toBe('locked');
      } finally {
        unregister();
      }
    });

    it('honors native confirmation immediately and ignores a late rejected lock after unlock', async () => {
      const handlers = new Map<string, (event: unknown) => void>();
      mocks.listen.mockImplementation(async (name, handler) => {
        handlers.set(name, handler);
        return () => handlers.delete(name);
      });
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      let reject!: () => void;
      mocks.lockJournal.mockReturnValueOnce(
        new Promise<void>((_, fail) => {
          reject = fail;
        }),
      );
      const pending = lockJournal();
      await vi.waitFor(() => expect(mocks.lockJournal).toHaveBeenCalled());
      handlers.get('journal-locked')!({ payload: { reason: 'suspend' } });
      expect(authState()).toBe('locked');
      await unlockJournal('pw');
      reject();
      await pending;
      flush();
      expect(authState()).toBe('unlocked');
      expect(error()).toBeNull();
      cleanup();
    });

    it('never remounts the editor on an unconfirmed unattended lock and permits retry', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      mocks.lockJournal.mockRejectedValueOnce('backend failed').mockResolvedValueOnce(undefined);
      await expect(lockJournal('unattended')).rejects.toThrow();
      expect(authState()).toBe('lock-failed');
      expect((await import('./editorSession')).editorSession()).toBeNull();
      await lockJournal('unattended');
      expect(mocks.lockJournal).toHaveBeenCalledTimes(2);
      expect(authState()).toBe('locked');
    });

    it.each(['manual', 'unattended'] as const)(
      'keeps a %s lock retry off the editor and shares one native call',
      async (mode) => {
        mocks.unlockJournal.mockResolvedValue(undefined);
        await unlockJournal('pw');
        mocks.lockJournal.mockRejectedValueOnce('backend failed');
        await expect(lockJournal('unattended')).rejects.toThrow();
        expect(authState()).toBe('lock-failed');
        let fail!: (reason: unknown) => void;
        mocks.lockJournal.mockReturnValueOnce(
          new Promise<void>((_, reject) => {
            fail = reject;
          }),
        );
        const retry = lockJournal(mode);
        // `locking` would mount MainLayout again; the retry must stay on its own screen.
        expect(authState()).toBe('lock-failed');
        expect(lockJournal(mode)).toBe(retry);
        await vi.waitFor(() => expect(mocks.lockJournal).toHaveBeenCalledTimes(2));
        fail('still failing');
        await expect(retry).rejects.toThrow();
        // Even a manual retry is never elective: it must not fall back to `unlocked`.
        expect(authState()).toBe('lock-failed');
        mocks.lockJournal.mockResolvedValueOnce(undefined);
        await lockJournal(mode);
        expect(authState()).toBe('locked');
      },
    );

    it.each([
      [true, 'locked'],
      [false, 'lock-failed'],
    ] as const)('sessionLost(%s) enters %s', async (locked, expected) => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      sessionLost(locked);
      expect(authState()).toBe(expected);
      expect((await import('./editorSession')).editorSession()).toBeNull();
    });

    it('disposes the editor when an OS lock interrupts a stalled manual flush', async () => {
      const handlers = new Map<string, (event: unknown) => void>();
      mocks.listen.mockImplementation(async (name, handler) => {
        handlers.set(name, handler);
        return () => handlers.delete(name);
      });
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      let fail!: () => void;
      const stalled = new Promise<void>((_, reject) => {
        fail = reject;
      });
      const unregister = registerCleanupCallback(() => stalled);
      try {
        const pending = lockJournal();
        handlers.get('journal-locking')!({ payload: 'suspend' });
        handlers.get('journal-locked')!({ payload: { reason: 'suspend' } });
        expect(authState()).toBe('locked');
        expect((await import('./editorSession')).editorSession()).toBeNull();
        fail();
        await pending;
        expect(authState()).toBe('locked');
        expect(mocks.lockJournal).not.toHaveBeenCalled();
      } finally {
        unregister();
        cleanup();
      }
    });

    it('coalesces overlapping lock requests before the reactive state settles', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      vi.useFakeTimers();
      mocks.lockJournal.mockResolvedValue(undefined);

      const first = lockJournal();
      const second = lockJournal();
      await vi.advanceTimersByTimeAsync(700);
      await Promise.all([first, second]);

      expect(mocks.lockJournal).toHaveBeenCalledTimes(1);
      expect(authState()).toBe('locked');
    });

    it('transitions unlocked → locking → locked across the animation delay', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      expect(authState()).toBe('unlocked');

      vi.useFakeTimers();
      mocks.lockJournal.mockResolvedValue(undefined);

      const pending = lockJournal();
      flush();
      expect(authState()).toBe('locking');

      await vi.advanceTimersByTimeAsync(700);
      await pending;

      expect(authState()).toBe('locked');
      expect(mocks.lockJournal).toHaveBeenCalled();
    });

    it('reverts to unlocked and surfaces a sanitized error when the backend lock fails', async () => {
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');

      mocks.lockJournal.mockRejectedValue('rusqlite failure');

      await expect(lockJournal()).rejects.toThrow();

      expect(authState()).toBe('unlocked');
      expect(error()).toBe(mapTauriError('rusqlite failure'));
    });
  });

  it('setupAuthEventListeners registers both backend lock listeners and runs cleanup on journal-locking', async () => {
    const handlers = new Map<string, (event: unknown) => void | Promise<void>>();
    mocks.listen.mockImplementation(
      async (event: string, cb: (event: unknown) => void | Promise<void>) => {
        handlers.set(event, cb);
        return () => handlers.delete(event);
      },
    );
    const order: string[] = [];
    const unregister = registerCleanupCallback(() => {
      order.push('cleanup');
    });

    const cleanup = await setupAuthEventListeners();

    expect(mocks.listen).toHaveBeenCalledWith('journal-locking', expect.any(Function));
    expect(mocks.listen).toHaveBeenCalledWith('journal-locked', expect.any(Function));

    await handlers.get('journal-locking')!({ payload: 'os-lock' });
    expect(order).toEqual(['cleanup']);
    expect(mocks.emit).not.toHaveBeenCalled();

    cleanup();
    unregister();
  });

  describe('OS-lock flush handshake (TODO-0170)', () => {
    function setupMockListeners() {
      const handlers = new Map<string, (event: unknown) => void | Promise<void>>();
      mocks.listen.mockImplementation(
        async (event: string, cb: (event: unknown) => void | Promise<void>) => {
          handlers.set(event, cb);
          return () => handlers.delete(event);
        },
      );
      return handlers;
    }

    it('freezes input synchronously, runs cleanup, emits positive ack, and unfreezes on journal-locked', async () => {
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('101');
      await unlockJournal('pw');

      let finishSave!: () => void;
      const unregister = registerCleanupCallback(
        () =>
          new Promise<void>((resolve) => {
            finishSave = resolve;
          }),
      );
      try {
        const flushPromise = handlers.get('journal-locking')!({
          payload: { reason: 'session lock', id: '1', session: '101' },
        });
        // Input must be frozen synchronously before cleanup finishes so continuous typing
        // cannot slip past snapshot capture.
        expect(document.documentElement.inert).toBe(true);
        expect(mocks.emit).not.toHaveBeenCalled();

        finishSave();
        await flushPromise;
        expect(mocks.emit).toHaveBeenCalledWith('journal-locking-ack-1', true);
        expect(document.documentElement.inert).toBe(true);

        handlers.get('journal-locked')!({ payload: { reason: 'session lock', session: '101' } });
        expect(authState()).toBe('locked');
        expect(lockNotice()).toBeNull();
        expect(document.documentElement.inert).toBe(false);
      } finally {
        unregister();
        cleanup();
      }
    });

    it('emits negative ack on cleanup failure and sets save-unconfirmed notice', async () => {
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('102');
      await unlockJournal('pw');

      const unregister = registerCleanupCallback(async () => {
        throw new Error('disk full');
      });
      try {
        await handlers.get('journal-locking')!({
          payload: { reason: 'system suspend', id: '2', session: '102' },
        });
        expect(mocks.emit).toHaveBeenCalledWith('journal-locking-ack-2', false);

        handlers.get('journal-locked')!({
          payload: { reason: 'system suspend', session: '102', save_unconfirmed: true },
        });
        flush();
        expect(authState()).toBe('locked');
        expect(lockNotice()).toBe('save-unconfirmed');
        expect(document.documentElement.inert).toBe(false);
      } finally {
        unregister();
        cleanup();
      }
    });

    it('sets save-unconfirmed notice when backend timed out without frontend receiving journal-locking', async () => {
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('103');
      await unlockJournal('pw');

      handlers.get('journal-locked')!({
        payload: { reason: 'session lock', session: '103', save_unconfirmed: true },
      });
      flush();
      expect(authState()).toBe('locked');
      expect(lockNotice()).toBe('save-unconfirmed');
      cleanup();
    });

    it('releases OS freeze on journal-locking-cancelled and on session replacement', async () => {
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('104');
      await unlockJournal('pw');

      const unregister = registerCleanupCallback(() => new Promise<void>(() => {}));
      try {
        void handlers.get('journal-locking')!({
          payload: { reason: 'session lock', id: '4', session: '104' },
        });
        expect(document.documentElement.inert).toBe(true);

        // Backend emits cancellation when the session already changed.
        handlers.get('journal-locking-cancelled')!({ payload: { id: '4' } });
        expect(document.documentElement.inert).toBe(false);

        // Also verify session replacement (unlocking a newer session) clears any active OS freeze.
        void handlers.get('journal-locking')!({
          payload: { reason: 'session lock', id: '5', session: '104' },
        });
        expect(document.documentElement.inert).toBe(true);
        vi.mocked(invoke).mockResolvedValueOnce('105');
        await unlockJournal('pw');
        expect(document.documentElement.inert).toBe(false);
      } finally {
        unregister();
        cleanup();
      }
    });

    it('ignores stale-session journal-locking and journal-locked events without resetting a newer session', async () => {
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('200');
      await unlockJournal('pw');

      await handlers.get('journal-locking')!({
        payload: { reason: 'session lock', id: '6', session: '199' },
      });
      expect(document.documentElement.inert).toBe(false);
      expect(mocks.emit).toHaveBeenCalledWith('journal-locking-ack-6', false);

      handlers.get('journal-locked')!({
        payload: { reason: 'session lock', session: '199', save_unconfirmed: true },
      });
      expect(authState()).toBe('unlocked');
      expect(lockNotice()).toBeNull();
      cleanup();
    });

    it('keeps input frozen if exit-cancelled fires while OS lock freeze is active', async () => {
      const { acquireInputFreeze } = await import('../lib/input-freeze');
      const handlers = setupMockListeners();
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      vi.mocked(invoke).mockResolvedValueOnce('300');
      await unlockJournal('pw');

      // Simulate exit.ts holding an input freeze before OS lock arrives.
      const releaseExitFreeze = acquireInputFreeze();
      expect(document.documentElement.inert).toBe(true);

      const unregister = registerCleanupCallback(async () => undefined);
      try {
        await handlers.get('journal-locking')!({
          payload: { reason: 'session lock', id: '7', session: '300' },
        });
        // Exit is cancelled while OS lock is still waiting for native confirmation.
        releaseExitFreeze();
        expect(document.documentElement.inert).toBe(true);

        handlers.get('journal-locked')!({ payload: { reason: 'session lock', session: '300' } });
        expect(document.documentElement.inert).toBe(false);
        expect(authState()).toBe('locked');
      } finally {
        unregister();
        cleanup();
      }
    });
  });

  describe('journal-locked lock notice', () => {
    async function emitLocked(reason: string) {
      const handlers = new Map<string, (event: unknown) => void | Promise<void>>();
      mocks.listen.mockImplementation(
        async (event: string, cb: (event: unknown) => void | Promise<void>) => {
          handlers.set(event, cb);
          return () => handlers.delete(event);
        },
      );
      const cleanup = await setupAuthEventListeners();
      mocks.unlockJournal.mockResolvedValue(undefined);
      await unlockJournal('pw');
      expect(authState()).toBe('unlocked');
      await handlers.get('journal-locked')!({ payload: { reason } });
      cleanup();
    }

    it('a background-task panic locks the journal and sets the notice', async () => {
      await emitLocked('background-task-failed');

      expect(authState()).toBe('locked');
      expect(lockNotice()).toBe('background-task-failed');
    });

    it('an ordinary backend lock sets no notice', async () => {
      await emitLocked('manual');

      expect(authState()).toBe('locked');
      expect(lockNotice()).toBeNull();
    });

    it('the next unlock clears the notice', async () => {
      await emitLocked('background-task-failed');

      await unlockJournal('pw');

      expect(lockNotice()).toBeNull();
    });
  });

  it.each([
    ['absent', undefined, 'journal-missing'],
    ['absent', { expectNew: true }, 'no-journal'],
    ['unreachable', undefined, 'journal-unreachable'],
    ['unreachable', { expectNew: true }, 'journal-unreachable'],
  ])('refreshAuthState with a file state of %s and %o → %s', async (state, opts, expected) => {
    mocks.journalFileState.mockResolvedValue(state);
    await refreshAuthState(opts);
    expect(authState()).toBe(expected);
    expect(mocks.isJournalUnlocked).not.toHaveBeenCalled();
  });

  it('createJournalHere shows the create screen of the selected journal', async () => {
    mocks.journalFileState.mockResolvedValue('absent');
    await refreshAuthState();
    createJournalHere();
    expect(authState()).toBe('no-journal');
  });

  it('goToJournalPicker keeps a given notice and clears an old error', () => {
    goToJournalPicker('notice');
    flush();
    expect(authState()).toBe('journal-select');
    expect(error()).toBe('notice');
    goToJournalPicker();
    flush();
    expect(error()).toBeNull();
  });

  it.each([['absent'], ['unreachable'], ['present'], [new Error('drive removed')]])(
    'ignores a late file check (%s) after the user went back to the list',
    async (reply) => {
      let settle!: () => void;
      mocks.journalFileState.mockImplementationOnce(
        () =>
          new Promise((resolve, reject) => {
            settle = () => (reply instanceof Error ? reject(reply) : resolve(reply));
          }),
      );
      const check = refreshAuthState();
      goToJournalPicker('notice');
      settle();
      await check;
      flush();
      expect(authState()).toBe('journal-select');
      expect(error()).toBe('notice');
      expect(mocks.isJournalUnlocked).not.toHaveBeenCalled();
    },
  );

  it('keeps the result of the newest of two file checks', async () => {
    let settle!: (state: string) => void;
    mocks.journalFileState
      .mockImplementationOnce(() => new Promise((resolve) => (settle = resolve)))
      .mockResolvedValueOnce('unreachable');
    const older = refreshAuthState();
    await refreshAuthState();
    settle('absent');
    await older;
    expect(authState()).toBe('journal-unreachable');
  });

  it('refreshAuthState → unlocked when the backend reports it unlocked', async () => {
    mocks.journalFileState.mockResolvedValue('present');
    mocks.isJournalUnlocked.mockResolvedValue(true);
    await refreshAuthState();
    expect(authState()).toBe('unlocked');
  });

  it('refreshAuthState → journal-select with an error when the check throws', async () => {
    mocks.journalFileState.mockRejectedValue('boom');
    await refreshAuthState();
    expect(authState()).toBe('journal-select');
    expect(error()).toBe('Failed to check journal status');
  });

  describe('automatic journal startup', () => {
    beforeEach(() => {
      mocks.activeJournalId.mockReturnValueOnce('local');
      mocks.journalFileState.mockResolvedValue('present');
    });

    it('opens the current local journal and loads its calendar', async () => {
      mocks.getAllEntryDates.mockResolvedValueOnce(['2026-03-05']);
      await initializeAuth();
      expect(mocks.unlockJournalAuto).toHaveBeenCalledOnce();
      expect(authState()).toBe('unlocked');
      expect(entryDates()).toEqual(['2026-03-05']);
    });

    it.each([
      ['absent', 'journal-missing'],
      ['unreachable', 'journal-unreachable'],
    ])('skips auto-unlock when the journal file is %s', async (state, expected) => {
      mocks.journalFileState.mockResolvedValueOnce(state);
      await initializeAuth();
      expect(authState()).toBe(expected);
      expect(mocks.unlockJournalAuto).not.toHaveBeenCalled();
    });

    it('shows the list with an error when the file check of a local journal fails', async () => {
      mocks.journalFileState.mockReset().mockRejectedValueOnce('boom');
      await initializeAuth();
      flush();
      expect(authState()).toBe('journal-select');
      expect(error()).toBe('Failed to check journal status');
      expect(mocks.unlockJournalAuto).not.toHaveBeenCalled();
    });

    it.each(['locked', 'lock-failed'])(
      'preserves %s after editor startup fails',
      async (expected) => {
        const ipc = vi.mocked(invoke);
        ipc.mockRejectedValueOnce(new Error('session unavailable'));
        if (expected === 'lock-failed') ipc.mockRejectedValueOnce(new Error('lock failed'));
        await initializeAuth();
        expect(ipc).toHaveBeenCalledWith('lock_diary');
        expect(authState()).toBe(expected);
        expect(mocks.getAllEntryDates).not.toHaveBeenCalled();
      },
    );
  });

  it('initializeAuth shows the journal list and checks no file when no journal is active', async () => {
    // The backend reports no active journal when the saved id is empty, unknown, or names a
    // journal with an unusable filename; startup must not probe the placeholder database path.
    mocks.journalFileState.mockResolvedValue('present');
    mocks.isJournalUnlocked.mockResolvedValue(false);

    await initializeAuth();

    expect(authState()).toBe('journal-select');
    expect(mocks.journalFileState).not.toHaveBeenCalled();
    expect(mocks.isJournalUnlocked).not.toHaveBeenCalled();
  });
});
