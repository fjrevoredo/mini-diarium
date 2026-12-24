import { Match, Show, Switch, createEffect, createSignal, onSettled } from 'solid-js';
import { authState, initializeAuth, lockJournal, setupAuthEventListeners } from './state/auth';
import { initializeTheme } from './lib/theme';
import { createLogger } from './lib/logger';
import { createImmediateBoolean } from './lib/createImmediateValue';
import { mapTauriError } from './lib/errors';
import { createFocusLossAutoLock } from './lib/focus-lock';
import { preferences } from './state/preferences';
import { setLocale, useI18n } from './i18n';
import { setSpellcheckEnabled, updateMenuLocale } from './lib/tauri';
import { isAboutOpen, setIsAboutOpen, isFeedbackOpen, setIsFeedbackOpen } from './state/ui';
import { loadNotifications } from './state/notifications';
import { activeJournalId } from './state/journals';
import { recordFirstSeenIfAbsent, checkSupportMilestone } from './state/support-milestone';
import JournalPicker from './components/auth/JournalPicker';
import JournalUnavailable from './components/auth/JournalUnavailable';
import PasswordCreation from './components/auth/PasswordCreation';
import PasswordPrompt from './components/auth/PasswordPrompt';
import MainLayout from './components/layout/MainLayout';
import AboutOverlay from './components/overlays/AboutOverlay';
import FeedbackOverlay from './components/overlays/FeedbackOverlay';

const log = createLogger('App');

function App() {
  const t = useI18n();
  const ACTIVITY_EVENTS = ['mousemove', 'keydown', 'click', 'touchstart', 'scroll'] as const;
  // The backend still holds the journal while a manual lock waits for a save.
  const needsAutoLock = () => authState() === 'unlocked' || authState() === 'locking';
  let idleTimer: ReturnType<typeof setTimeout> | null = null;
  const [retryingLock, setRetryingLock] = createImmediateBoolean(false);
  const [lockRetryError, setLockRetryError] = createSignal<string | null>(null);

  // The retry screen replaces MainLayout and stays mounted while retrying, so a
  // second click must be ignored rather than queue another native lock.
  async function retryLock() {
    if (retryingLock()) return;
    setRetryingLock(true);
    setLockRetryError(null);
    try {
      await lockJournal('unattended');
    } catch (err) {
      setLockRetryError(mapTauriError(err, t));
    } finally {
      setRetryingLock(false);
    }
  }

  // Sync locale signal from persisted preference — runs immediately on mount
  // and re-runs whenever preferences().language changes.
  // Also updates native OS menu labels via the backend command.
  createEffect(
    () => preferences().language,
    (lang) => {
      setLocale(lang);
      void updateMenuLocale(lang);
    },
  );

  // Push the spellcheck preference down to the WebView itself. The HTML `spellcheck`
  // attribute in the editor is enough on Windows/macOS, but WebKitGTK runs no checker
  // until it is enabled on the web context — see src-tauri/src/spellcheck.rs. Kept
  // separate from the locale effect: different concern, and it must re-run on either input.
  createEffect(
    () => ({ enableSpellcheck: preferences().enableSpellcheck, language: preferences().language }),
    ({ enableSpellcheck, language }) => {
      void setSpellcheckEnabled(enableSpellcheck, language);
    },
  );

  createEffect(
    () => ({
      autoLockEnabled: preferences().autoLockEnabled,
      autoLockTimeout: preferences().autoLockTimeout,
      active: needsAutoLock(),
    }),
    ({ autoLockEnabled, autoLockTimeout, active }) => {
      if (!autoLockEnabled || !active) return;

      function handleActivity() {
        if (idleTimer !== null) clearTimeout(idleTimer);
        idleTimer = setTimeout(
          () => void lockJournal('unattended').catch(() => undefined),
          autoLockTimeout * 1000,
        );
      }

      handleActivity(); // start initial timer
      ACTIVITY_EVENTS.forEach((e) =>
        document.addEventListener(e, handleActivity, { passive: true }),
      );

      return () => {
        if (idleTimer !== null) {
          clearTimeout(idleTimer);
          idleTimer = null;
        }
        ACTIVITY_EVENTS.forEach((e) => document.removeEventListener(e, handleActivity));
      };
    },
  );

  // A retry error belongs to one lock-failed episode only.
  createEffect(
    () => authState() === 'lock-failed',
    (failed) => {
      if (!failed) setLockRetryError(null);
    },
  );

  // Records the journal's first-seen timestamp once, then recomputes whether a
  // support-milestone rung is pending. Runs once per unlock (not per keystroke) —
  // see docs/archive/project-support-overlay-plan.md Assumptions.
  createEffect(
    () => ({ state: authState(), journalId: activeJournalId() }),
    ({ state, journalId }) => {
      if (state !== 'unlocked') return;
      if (journalId === null) return;

      recordFirstSeenIfAbsent(journalId);
      void checkSupportMilestone();
    },
  );

  createFocusLossAutoLock({
    enabled: () => preferences().autoLockOnFocusLoss,
    isUnlocked: needsAutoLock,
    lock: () => void lockJournal('unattended').catch(() => undefined),
  });

  onSettled(() => {
    void initializeAuth();
    initializeTheme();
    void loadNotifications();

    let cleanupAuthListeners: (() => void) | undefined;
    let disposed = false;
    void setupAuthEventListeners()
      .then((cleanup) => {
        if (disposed) cleanup();
        else cleanupAuthListeners = cleanup;
      })
      .catch((error) => {
        // Listener setup failure should not block app startup.
        log.error('Failed to setup auth event listeners:', error);
      });

    return () => {
      disposed = true;
      cleanupAuthListeners?.();
    };
  });

  return (
    <>
      <Switch>
        <Match when={authState() === 'checking'}>
          <div class="flex h-full items-center justify-center bg-secondary">
            <div class="text-center">
              <div class="mb-4 h-12 w-12 animate-spin rounded-full border-4 spinner-border border-t-transparent mx-auto" />
              <p class="text-secondary">{t('layout.loading')}</p>
            </div>
          </div>
        </Match>

        <Match when={authState() === 'journal-select'}>
          <JournalPicker />
        </Match>

        <Match when={authState() === 'no-journal'}>
          <PasswordCreation />
        </Match>

        <Match when={authState() === 'journal-missing'}>
          <JournalUnavailable missing />
        </Match>

        <Match when={authState() === 'journal-unreachable'}>
          <JournalUnavailable missing={false} />
        </Match>

        <Match when={authState() === 'lock-failed'}>
          <div class="flex h-screen flex-col items-center justify-center gap-3">
            <button
              type="button"
              class="rounded-md interactive-primary px-4 py-2 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
              disabled={retryingLock()}
              aria-busy={retryingLock() ? 'true' : undefined}
              aria-describedby={lockRetryError() ? 'lock-retry-error' : undefined}
              onClick={() => void retryLock()}
            >
              {t('layout.header.lockJournal')}
            </button>
            <Show when={lockRetryError()}>
              {(message) => (
                <p id="lock-retry-error" class="text-sm text-error" role="alert">
                  {message()}
                </p>
              )}
            </Show>
          </div>
        </Match>

        <Match when={authState() === 'locked'}>
          <PasswordPrompt />
        </Match>

        <Match when={needsAutoLock()}>
          <MainLayout />
        </Match>
      </Switch>

      {/* Lock backdrop — fades in over the mounted MainLayout, then locked state unmounts it */}
      <Show when={authState() === 'locking'}>
        <div class="lock-backdrop" aria-hidden="true" />
      </Show>

      <AboutOverlay isOpen={isAboutOpen()} onClose={() => setIsAboutOpen(false)} />
      <FeedbackOverlay isOpen={isFeedbackOpen()} onClose={() => setIsFeedbackOpen(false)} />
    </>
  );
}

export default App;
