import { bootstrapEditorSession, invalidateEditorSession, drainEditor } from './editorSession';
import { createSignal, untrack } from 'solid-js';
import { createImmediateValue } from '../lib/createImmediateValue';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import * as tauri from '../lib/tauri';
import { setEntryDates, executeCleanupCallbacks, refreshLockedDates } from './entries';
import { createLogger } from '../lib/logger';
import { mapTauriError } from '../lib/errors';
import { journals, activeJournalId, loadJournals } from './journals';
import { resetSessionState } from './session';
import { loadAllTags } from './tags';
import { startOnboarding } from './onboarding';

const log = createLogger('Auth');

export type AuthState =
  'checking' | 'journal-select' | 'no-journal' | 'locked' | 'locking' | 'unlocked';

const [authState, setAuthState] = createImmediateValue<AuthState>('checking');
const [error, setError] = createSignal<string | null>(null);
const [authMethods, setAuthMethods] = createImmediateValue<tauri.AuthMethodInfo[]>([]);

/** Why the backend locked the journal, when the unlock screen must say so. */
export type LockNotice = 'background-task-failed';
const [lockNotice, setLockNotice] = createSignal<LockNotice | null>(null);

interface JournalLockedEventPayload {
  reason?: string;
}

export function resetAuthTransientState(): void {
  setError(null);
  setAuthMethods([]);
}

export function resetForLockedSession(): void {
  invalidateEditorSession();
  resetSessionState();
  resetAuthTransientState();
  setAuthState('locked');
}

async function prepareUnlockedSession(): Promise<void> {
  await bootstrapEditorSession();
  resetSessionState();
  resetAuthTransientState();
  setLockNotice(null);
  setAuthState('unlocked');
  // Populate the locked-entry indicators for the freshly unlocked journal.
  // Fire-and-forget: indicators are cosmetic and the DB is already unlocked here.
  void refreshLockedDates();
}

// Refresh auth state using the current backend journal path without reloading journal metadata.
export async function refreshAuthState(): Promise<void> {
  try {
    const exists = await tauri.journalExists();
    if (!exists) {
      invalidateEditorSession();
      resetSessionState();
      resetAuthTransientState();
      setAuthState('no-journal');
      return;
    }

    const unlocked = await tauri.isJournalUnlocked();
    if (unlocked) {
      await bootstrapEditorSession();
      setAuthState('unlocked');
    } else {
      resetForLockedSession();
    }
  } catch (err) {
    log.error('Failed to refresh auth state:', err);
    resetSessionState();
    setAuthMethods([]);
    setError('Failed to check journal status');
    setAuthState('journal-select');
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

  if (activeJournalId() !== null) {
    const activeJournal = journals().find((j) => j.id === activeJournalId());
    if (activeJournal?.auto_protected) {
      // Attempt silent auto-unlock; fall back to lock screen on failure
      try {
        const exists = await tauri.journalExists();
        if (!exists) {
          setAuthState('no-journal');
          return;
        }
        await tauri.unlockJournalAuto();
        await prepareUnlockedSession();
        const dates = await tauri.getAllEntryDates();
        setEntryDates(dates);
        await loadAllTags();
      } catch (err) {
        log.warn('Auto-unlock failed, falling back to lock screen:', err);
        resetForLockedSession();
      }
    } else {
      await refreshAuthState();
    }
  } else {
    setAuthState('journal-select');
  }
}

export async function createJournalAutoProtected(): Promise<void> {
  try {
    setError(null);
    await tauri.createJournalAuto();
    // Reload journals so auto_protected = true is reflected in the signal.
    // Without this, locking the journal in the same session would show the
    // password form instead of auto-unlocking (journals() would be stale).
    await loadJournals();
    startOnboarding();
    await prepareUnlockedSession();
    log.info('Local-only journal created');
    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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
    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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

// Navigate back to the journal picker (e.g. from PasswordPrompt or PasswordCreation).
export function goToJournalPicker(): void {
  invalidateEditorSession();
  resetAuthTransientState();
  setLockNotice(null);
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

    // Fetch entry dates after creating diary
    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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

    // Fetch entry dates after unlocking diary
    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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

    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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

    const dates = await tauri.getAllEntryDates();
    setEntryDates(dates);
    await loadAllTags();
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
let lockInFlight: Promise<void> | null = null;

// Lock journal
export function lockJournal(): Promise<void> {
  if (lockInFlight) return lockInFlight;
  lockInFlight = drainEditor(performLock).finally(() => {
    lockInFlight = null;
  });
  return lockInFlight;
}

async function performLock(): Promise<void> {
  try {
    setError(null);
    setAuthState('locking');
    await Promise.all([
      (async () => {
        await executeCleanupCallbacks();
        await tauri.lockJournal();
        invalidateEditorSession();
      })(),
      new Promise<void>((resolve) => setTimeout(resolve, LOCK_ANIMATION_MS)),
    ]);
    if (authState() === 'locking') {
      resetForLockedSession();
      log.info('Journal locked');
    }
  } catch (err) {
    if (authState() === 'locking') setAuthState('unlocked');
    const message = mapTauriError(err);
    setError(message);
    throw new Error(message, { cause: err });
  }
}

// Listen for backend-originated lock events (e.g. OS session lock).
export async function setupAuthEventListeners(): Promise<() => void> {
  const unlistenJournalLocking: UnlistenFn = await listen<string>(
    'journal-locking',
    async (event) => {
      const reason = event.payload ?? 'unknown';
      log.info(`Journal locking by backend (${reason})`);
      await executeCleanupCallbacks();
    },
  );

  const unlistenJournalLocked: UnlistenFn = await listen<JournalLockedEventPayload>(
    'journal-locked',
    (event) => {
      const reason = event.payload?.reason ?? 'unknown';
      // If already in 'locking', the animation timer in lockJournal() owns the transition.
      // Only force-transition for OS-initiated locks (screen lock, suspend) where authState is 'unlocked'.
      if (untrack(authState) !== 'locking') {
        resetForLockedSession();
      }
      // Set after the reset: resetForLockedSession clears transient auth state.
      if (reason === 'background-task-failed') {
        setLockNotice('background-task-failed');
      }
      log.info(`Journal locked by backend (${reason})`);
    },
  );

  return () => {
    unlistenJournalLocking();
    unlistenJournalLocked();
  };
}

export { authState, error, authMethods, setAuthMethods, lockNotice };
