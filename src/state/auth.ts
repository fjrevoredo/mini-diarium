import {
  abortEditorDrain,
  editorDraining,
  editorSession,
  bootstrapEditorSession,
  invalidateEditorSession,
  drainEditor,
} from './editorSession';
import { createSignal } from 'solid-js';
import { createImmediateValue } from '../lib/createImmediateValue';
import { acquireInputFreeze } from '../lib/input-freeze';
import { emit, listen, UnlistenFn } from '@tauri-apps/api/event';
import * as tauri from '../lib/tauri';
import { loadEntryDates, executeCleanupCallbacks, refreshLockedDates } from './entries';
import { createLogger } from '../lib/logger';
import { mapTauriError } from '../lib/errors';
import { journals, activeJournalId, loadJournals } from './journals';
import { resetSessionState } from './session';
import { loadAllTags } from './tags';
import { loadDailyHeadings } from './templates';
import { startOnboarding } from './onboarding';
import { cancelJobForTransition, clearInterruptedJob } from './jobs';

const log = createLogger('Auth');

export type AuthState =
  | 'checking'
  | 'journal-select'
  /** The create screen. Only for a journal that the user makes now. */
  | 'no-journal'
  /** A saved journal whose folder is reachable, but whose file is not in it. */
  | 'journal-missing'
  /** A saved journal whose location cannot be read, for example on an unplugged drive. */
  | 'journal-unreachable'
  | 'locked'
  | 'locking'
  | 'lock-failed'
  | 'unlocked';

const [authState, writeAuthState] = createImmediateValue<AuthState>('checking');

/** Counts the screen changes and the file checks, so that a late reply can see it is late. */
let transition = 0;

function setAuthState(state: AuthState): void {
  transition += 1;
  writeAuthState(state);
}

/** Starts a file check. The result tells whether nothing newer started or changed the screen. */
function beginFileCheck(): () => boolean {
  const mine = ++transition;
  return () => mine === transition;
}

const [error, setError] = createSignal<string | null>(null);
const [authMethods, setAuthMethods] = createImmediateValue<tauri.AuthMethodInfo[]>([]);

/** Why the backend locked the journal, when the unlock screen must say so. */
export type LockNotice = 'background-task-failed' | 'save-unconfirmed';
const [lockNotice, setLockNotice] = createSignal<LockNotice | null>(null);

type JournalLockingEventPayload =
  | string
  | {
      reason?: string;
      id?: string;
      session?: string;
    };

interface JournalLockingCancelledPayload {
  id?: string;
}

interface JournalLockedEventPayload {
  reason?: string;
  session?: string;
  save_unconfirmed?: boolean;
}

export function resetAuthTransientState(): void {
  setError(null);
  setAuthMethods([]);
}

export function resetForLockedSession(): void {
  releaseOsInputFreeze();
  invalidateEditorSession();
  resetSessionState();
  resetAuthTransientState();
  setAuthState('locked');
}

/**
 * The editor session was lost (bootstrap or restore reconciliation failed). Only a
 * confirmed native lock shows the unlock screen; otherwise the journal may still be
 * open, so offer the lock retry instead.
 */
export function sessionLost(locked: boolean): void {
  resetForLockedSession();
  if (!locked) setAuthState('lock-failed');
}

async function prepareUnlockedSession(): Promise<void> {
  releaseOsInputFreeze();
  await bootstrapEditorSession(sessionLost);
  resetSessionState();
  resetAuthTransientState();
  setLockNotice(null);
  clearInterruptedJob();
  setAuthState('unlocked');
  // Populate the locked-entry indicators for the freshly unlocked journal.
  // A cosmetic read failure must never send an open journal back to the lock screen.
  await Promise.allSettled([
    refreshLockedDates(),
    loadEntryDates(),
    loadAllTags(),
    loadDailyHeadings(),
  ]);
}

/**
 * Shows the screen for a selected journal without a usable file. Returns false when the file
 * is there, and true when the caller has nothing more to do. The create screen needs
 * `expectNew`: a saved journal without its file must not look like a new one.
 */
async function showIfNoFile(isCurrent: () => boolean, expectNew = false): Promise<boolean> {
  const file = await tauri.journalFileState();
  if (!isCurrent()) return true;
  if (file === 'present') return false;
  invalidateEditorSession();
  resetSessionState();
  resetAuthTransientState();
  if (file === 'unreachable') setAuthState('journal-unreachable');
  else setAuthState(expectNew ? 'no-journal' : 'journal-missing');
  return true;
}

function showFileCheckFailed(err: unknown): void {
  log.error('Failed to refresh auth state:', err);
  resetSessionState();
  setAuthMethods([]);
  setError('Failed to check journal status');
  setAuthState('journal-select');
}

// Refresh auth state using the current backend journal path without reloading journal metadata.
export async function refreshAuthState(opts?: { expectNew?: boolean }): Promise<void> {
  const isCurrent = beginFileCheck();
  try {
    if (await showIfNoFile(isCurrent, opts?.expectNew)) return;

    const unlocked = await tauri.isJournalUnlocked();
    if (!isCurrent()) return;
    if (unlocked) {
      await bootstrapEditorSession(sessionLost);
      setAuthState('unlocked');
      await loadDailyHeadings();
    } else {
      resetForLockedSession();
    }
  } catch (err) {
    if (!isCurrent() || authState() === 'lock-failed' || authState() === 'unlocked') return;
    showFileCheckFailed(err);
  }
}

// Initialize auth + journals on app load — auto-selects last journal if available.
export async function initializeAuth(): Promise<void> {
  try {
    await loadJournals();
  } catch (err) {
    log.error('Failed to load journals:', err);
    setError('Failed to load journal list');
  }

  const id = activeJournalId();
  if (id === null) {
    setAuthState('journal-select');
    return;
  }
  const activeJournal = journals().find((journal) => journal.id === id);
  if (!activeJournal?.auto_protected) return refreshAuthState();

  const isCurrent = beginFileCheck();
  try {
    if (await showIfNoFile(isCurrent)) return;
  } catch (err) {
    if (isCurrent()) showFileCheckFailed(err);
    return;
  }

  try {
    await tauri.unlockJournalAuto();
    await prepareUnlockedSession();
  } catch (err) {
    log.warn('Auto-unlock failed:', err);
    // Keep the retry screen if locking failed, or a newer session if it succeeded.
    if (authState() !== 'lock-failed' && authState() !== 'unlocked') resetForLockedSession();
  }
}

export async function createJournalAutoProtected(): Promise<void> {
  try {
    setError(null);
    await tauri.createJournalAuto();
    startOnboarding();
    await prepareUnlockedSession();
    // Reload journals so auto_protected = true is reflected in the signal.
    // Without this, locking the journal in the same session would show the
    // password form instead of auto-unlocking (journals() would be stale).
    await loadJournals().catch(() => log.warn('Journal list refresh failed'));
    log.info('Local-only journal created');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

export async function unlockJournalAutoProtected(): Promise<void> {
  try {
    setError(null);
    await tauri.unlockJournalAuto();
    await prepareUnlockedSession();
    log.info('Local-only journal auto-unlocked');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Refresh the global auth methods list from the backend.
// Call after any mutation (registration, removal, password change) or when a UI surface
// that displays auth methods is opened.
export async function loadAuthMethods(): Promise<void> {
  const methods = await tauri.listAuthMethods();
  setAuthMethods(methods);
}

/** Shows the create screen for a saved journal whose file is gone, at the user's request. */
export function createJournalHere(): void {
  setAuthState('no-journal');
}

// Navigate back to the journal picker (e.g. from PasswordPrompt or PasswordCreation).
// The picker shows `notice` when there is one.
export function goToJournalPicker(notice?: string): void {
  invalidateEditorSession();
  resetAuthTransientState();
  if (notice) setError(notice);
  setLockNotice(null);
  clearInterruptedJob();
  setAuthState('journal-select');
}

// Create new journal
export async function createJournal(password: string): Promise<void> {
  try {
    setError(null);
    await tauri.createJournal(password);
    startOnboarding();
    await prepareUnlockedSession();
    log.info('Journal created');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Unlock existing journal with password
export async function unlockJournal(password: string): Promise<void> {
  try {
    setError(null);
    await tauri.unlockJournal(password);
    await prepareUnlockedSession();
    log.info('Journal unlocked');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Unlock existing diary with keypair key file
export async function unlockWithKeypair(keyPath: string): Promise<void> {
  try {
    setError(null);
    await tauri.unlockJournalWithKeypair(keyPath);
    await prepareUnlockedSession();
    log.info('Journal unlocked with key file');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Unlock with all auth methods simultaneously (multi-auth)
export async function unlockAllMethods(credentials: tauri.MultiAuthCredential[]): Promise<void> {
  try {
    setError(null);
    await tauri.unlockJournalAllMethods(credentials);
    await prepareUnlockedSession();
    log.info('Journal unlocked via multi-auth');
  } catch (err) {
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Enable/disable require-all-auth for the active journal
export async function setRequireAllAuth(enabled: boolean): Promise<void> {
  await tauri.setRequireAllAuth(enabled);
  await loadJournals();
}

const LOCK_ANIMATION_MS = 700;
const LOCK_FLUSH_MS = 1000;
type LockMode = 'manual' | 'unattended';
type LockAttempt = {
  /** Retrying from `lock-failed`: no editor exists, so nothing may remount it. */
  retry: boolean;
  mandatory: boolean;
  missed: boolean;
  stop: () => void;
  deadline: Promise<void>;
  timer?: ReturnType<typeof setTimeout>;
  result: Promise<void>;
};
let activeLock: LockAttempt | undefined;

function requireLock(attempt: LockAttempt) {
  if (attempt.mandatory) return;
  attempt.mandatory = true;
  attempt.timer = setTimeout(attempt.stop, LOCK_FLUSH_MS);
}

function releaseAttempt(attempt: LockAttempt) {
  clearTimeout(attempt.timer);
  attempt.stop();
  if (activeLock === attempt) activeLock = undefined;
}

export function lockJournal(mode: LockMode = 'manual'): Promise<void> {
  if (activeLock) {
    if (mode === 'unattended') requireLock(activeLock);
    return activeLock.result;
  }
  const retry = authState() === 'lock-failed';
  if (!retry && authState() !== 'unlocked') return Promise.resolve();
  let stop!: () => void;
  const deadline = new Promise<void>((resolve) => {
    stop = resolve;
  });
  const attempt: LockAttempt = {
    retry,
    mandatory: false,
    missed: retry,
    deadline,
    stop,
    result: Promise.resolve(),
  };
  activeLock = attempt;
  // A retry is never elective: a failure must return to `lock-failed`, not `unlocked`.
  if (mode === 'unattended' || retry) requireLock(attempt);
  const run = () => performLock(attempt);
  // An elective transition cannot veto an unattended lock.
  const operation = attempt.mandatory && editorDraining() ? run() : drainEditor(run);
  attempt.result = operation.finally(() => releaseAttempt(attempt));
  return attempt.result;
}

async function flushForLock(attempt: LockAttempt) {
  // Dispatch before cleanup. Waiting for cancellation itself would introduce a new lock dependency.
  cancelJobForTransition();
  void tauri.cancelSearch().catch(() => log.warn('Search cancellation unavailable'));
  const cleanup = executeCleanupCallbacks().then(() => true);
  try {
    attempt.missed = !(await Promise.race([cleanup, attempt.deadline]));
  } catch (err) {
    if (!attempt.mandatory) throw err;
    attempt.missed = true;
  } finally {
    clearTimeout(attempt.timer);
  }
}

async function performLock(attempt: LockAttempt): Promise<void> {
  try {
    setError(null);
    // `locking` keeps MainLayout mounted for the backdrop. A retry stays on its own
    // screen: the editor was already disposed and must not be remounted.
    if (!attempt.retry) setAuthState('locking');
    const animation = attempt.retry
      ? Promise.resolve()
      : new Promise<void>((resolve) => setTimeout(resolve, LOCK_ANIMATION_MS));
    if (!attempt.missed) await flushForLock(attempt);
    if (activeLock !== attempt) return;
    if (attempt.missed) invalidateEditorSession();
    await tauri.lockJournal();
    if (activeLock !== attempt) return;
    invalidateEditorSession();
    await animation;
    if (activeLock === attempt) confirmLock();
  } catch (err) {
    if (activeLock !== attempt) return;
    if (attempt.mandatory) {
      invalidateEditorSession();
      resetSessionState();
      setAuthState('lock-failed');
    } else setAuthState('unlocked');
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

let osFlushPending: symbol | undefined;
let osFreeze: { id?: string; release: () => void } | undefined;

function releaseOsInputFreeze() {
  const active = osFreeze;
  osFreeze = undefined;
  active?.release();
}

function confirmLock(saveUnconfirmed = false) {
  const missed = saveUnconfirmed || activeLock?.missed || osFlushPending;
  osFlushPending = undefined;
  releaseOsInputFreeze();
  if (activeLock) releaseAttempt(activeLock);
  abortEditorDrain();
  resetForLockedSession();
  if (missed) setLockNotice('save-unconfirmed');
}

function parseLockingPayload(payload: JournalLockingEventPayload | undefined): {
  reason: string;
  id?: string;
  session?: string;
} {
  if (typeof payload === 'object' && payload !== null) {
    return {
      reason: payload.reason ?? 'unknown',
      id: payload.id,
      session: payload.session,
    };
  }
  return { reason: payload ?? 'unknown' };
}

async function handleJournalLocking(
  payload: JournalLockingEventPayload | undefined,
): Promise<void> {
  const { reason, id, session } = parseLockingPayload(payload);
  log.info(`Journal locking by backend (${reason})`);

  if (session !== undefined && editorSession() !== session) {
    if (id !== undefined) {
      await emit(`journal-locking-ack-${id}`, false).catch(() => undefined);
    }
    return;
  }

  if (id !== undefined) {
    // Synchronously freeze editor input before capturing any snapshot so continuous typing
    // cannot slip past flushCurrent. Only acquired for request-scoped OS locks, which
    // always emit a terminal `journal-locked` or `journal-locking-cancelled` event.
    releaseOsInputFreeze();
    osFreeze = { id, release: acquireInputFreeze() };
    if (activeLock) requireLock(activeLock);
  }

  const token = Symbol();
  osFlushPending = token;
  let ok = false;
  try {
    await executeCleanupCallbacks();
    if (osFlushPending === token && (session === undefined || editorSession() === session)) {
      osFlushPending = undefined;
      ok = true;
    }
  } catch {
    log.warn('Save before system lock was not confirmed');
  }

  if (id !== undefined) {
    await emit(`journal-locking-ack-${id}`, ok).catch(() => undefined);
  }
}

// Listen for backend-originated lock events (e.g. OS session lock).
export async function setupAuthEventListeners(): Promise<() => void> {
  const unlistenJournalLocking: UnlistenFn = await listen<JournalLockingEventPayload>(
    'journal-locking',
    (event) => handleJournalLocking(event.payload),
  );

  const unlistenJournalLockingCancelled: UnlistenFn = await listen<JournalLockingCancelledPayload>(
    'journal-locking-cancelled',
    (event) => {
      const id = event.payload?.id;
      if (id !== undefined && osFreeze?.id === id) {
        osFlushPending = undefined;
        releaseOsInputFreeze();
      }
    },
  );

  const unlistenJournalLocked: UnlistenFn = await listen<JournalLockedEventPayload>(
    'journal-locked',
    (event) => {
      const reason = event.payload?.reason ?? 'unknown';
      const session = event.payload?.session;
      const current = editorSession();
      if (session !== undefined && current !== null && current !== session) {
        log.info(`Ignoring stale backend lock event (${reason})`);
        return;
      }
      // Native confirmation owns the boundary, even during a stalled manual flush.
      confirmLock(event.payload?.save_unconfirmed === true);
      // Set after the reset: resetForLockedSession clears transient auth state.
      if (reason === 'background-task-failed') {
        setLockNotice('background-task-failed');
      }
      log.info(`Journal locked by backend (${reason})`);
    },
  );

  return () => {
    releaseOsInputFreeze();
    unlistenJournalLocking();
    unlistenJournalLockingCancelled();
    unlistenJournalLocked();
  };
}

export { authState, error, authMethods, setAuthMethods, lockNotice };
