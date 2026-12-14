import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createSignal, flush } from 'solid-js';
import { renderWithI18n } from './test/i18n-test-utils';
import type { AuthState } from './state/auth';
import type { Preferences } from './state/preferences';
import App from './App';

type MinimalPreferences = Pick<
  Preferences,
  'language' | 'autoLockEnabled' | 'autoLockTimeout' | 'autoLockOnFocusLoss' | 'enableSpellcheck'
>;

const DEFAULT_PREFERENCES: MinimalPreferences = {
  language: 'en',
  autoLockEnabled: false,
  autoLockTimeout: 300,
  autoLockOnFocusLoss: false,
  enableSpellcheck: true,
};

const { mockAuthState, mockInitializeAuth, mockLockJournal, mockSetupAuthEventListeners } =
  vi.hoisted(() => ({
    mockAuthState: vi.fn<() => AuthState>(() => 'checking'),
    mockInitializeAuth: vi.fn(),
    mockLockJournal: vi.fn(() => Promise.resolve()),
    mockSetupAuthEventListeners: vi.fn(() => Promise.resolve(() => {})),
  }));

vi.mock('./state/auth', () => ({
  authState: mockAuthState,
  initializeAuth: mockInitializeAuth,
  lockJournal: mockLockJournal,
  setupAuthEventListeners: mockSetupAuthEventListeners,
}));

const { mockPreferences } = vi.hoisted(() => ({
  mockPreferences: vi.fn<() => MinimalPreferences>(),
}));

vi.mock('./state/preferences', () => ({
  preferences: mockPreferences,
}));

// Back the mocked `preferences()` with a real signal so App's createEffects re-run when a
// test changes a preference — a plain `mockReturnValue` is invisible to SolidJS tracking.
// Handing the accessor itself to the mock is the point: App calls it from inside its own
// createEffects, so tracking happens there rather than at this module-level reference.
const [preferenceState, setPreferenceState] = createSignal(DEFAULT_PREFERENCES);
// eslint-disable-next-line solid/reactivity
mockPreferences.mockImplementation(preferenceState);

vi.mock('./lib/theme', () => ({
  initializeTheme: vi.fn(),
}));

vi.mock('./state/notifications', () => ({
  loadNotifications: vi.fn(() => Promise.resolve()),
}));

const { mockSetSpellcheckEnabled } = vi.hoisted(() => ({
  mockSetSpellcheckEnabled: vi.fn(() => Promise.resolve()),
}));

vi.mock('./lib/tauri', () => ({
  updateMenuLocale: vi.fn(() => Promise.resolve()),
  setSpellcheckEnabled: mockSetSpellcheckEnabled,
}));

const { mockCreateFocusLossAutoLock } = vi.hoisted(() => ({
  mockCreateFocusLossAutoLock: vi.fn(),
}));

vi.mock('./lib/focus-lock', () => ({
  createFocusLossAutoLock: mockCreateFocusLossAutoLock,
}));

// Stub out the heavy per-authState screens. App.tsx imports these eagerly (ES module
// imports are evaluated regardless of which <Match> branch renders), which would
// otherwise pull their entire real subtree — MainLayout's full app shell included —
// into this file's coverage instrumentation even though this test only exercises the
// 'checking' branch. Mocking them keeps this a thin wiring test for App.tsx itself.
vi.mock('./components/auth/JournalPicker', () => ({ default: () => null }));
vi.mock('./components/auth/PasswordCreation', () => ({ default: () => null }));
vi.mock('./components/auth/PasswordPrompt', () => ({ default: () => null }));
vi.mock('./components/layout/MainLayout', () => ({ default: () => null }));
vi.mock('./components/overlays/AboutOverlay', () => ({ default: () => null }));

beforeEach(() => {
  vi.clearAllMocks();
  mockAuthState.mockReturnValue('checking');
  setPreferenceState(DEFAULT_PREFERENCES);
});

describe('App — focus-loss auto-lock wiring (TODO-0068)', () => {
  it('unregisters auth listeners that finish registering after unmount', async () => {
    let finish!: (cleanup: () => void) => void;
    mockSetupAuthEventListeners.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const cleanup = vi.fn();
    const { unmount } = renderWithI18n(() => <App />);
    unmount();
    finish(cleanup);
    await Promise.resolve();
    expect(cleanup).toHaveBeenCalledOnce();
  });
  it('calls createFocusLossAutoLock once with accessors proxying preferences and auth state', () => {
    renderWithI18n(() => <App />);

    expect(mockCreateFocusLossAutoLock).toHaveBeenCalledTimes(1);
    const options = mockCreateFocusLossAutoLock.mock.calls[0][0];

    setPreferenceState({ ...DEFAULT_PREFERENCES, autoLockOnFocusLoss: true });
    flush();
    expect(options.enabled()).toBe(true);

    setPreferenceState({ ...DEFAULT_PREFERENCES, autoLockOnFocusLoss: false });
    flush();
    expect(options.enabled()).toBe(false);

    mockAuthState.mockReturnValue('unlocked');
    expect(options.isUnlocked()).toBe(true);

    mockAuthState.mockReturnValue('locking');
    expect(options.isUnlocked()).toBe(true);
    mockAuthState.mockReturnValue('locked');
    expect(options.isUnlocked()).toBe(false);

    options.lock();
    expect(mockLockJournal).toHaveBeenCalledTimes(1);
    expect(mockLockJournal).toHaveBeenCalledWith('unattended');
  });
});

describe('App — idle auto-lock', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mockAuthState.mockReturnValue('unlocked');
    setPreferenceState({ ...DEFAULT_PREFERENCES, autoLockEnabled: true, autoLockTimeout: 60 });
    flush();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it.each(['unlocked', 'locking'] as const)(
    'locks after the timeout without activity while %s',
    (state) => {
      mockAuthState.mockReturnValue(state);
      renderWithI18n(() => <App />);
      flush();

      vi.advanceTimersByTime(59_999);
      expect(mockLockJournal).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(mockLockJournal).toHaveBeenCalledTimes(1);
      expect(mockLockJournal).toHaveBeenCalledWith('unattended');
    },
  );

  it('restarts the timeout on activity', () => {
    renderWithI18n(() => <App />);
    flush();

    vi.advanceTimersByTime(59_000);
    document.dispatchEvent(new KeyboardEvent('keydown'));
    vi.advanceTimersByTime(59_000);
    expect(mockLockJournal).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1_000);
    expect(mockLockJournal).toHaveBeenCalledTimes(1);
    expect(mockLockJournal).toHaveBeenCalledWith('unattended');
  });

  it('applies a changed timeout and drops the old timer', () => {
    renderWithI18n(() => <App />);
    flush();

    setPreferenceState({ ...DEFAULT_PREFERENCES, autoLockEnabled: true, autoLockTimeout: 120 });
    flush();
    vi.advanceTimersByTime(119_999);
    expect(mockLockJournal).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(mockLockJournal).toHaveBeenCalledTimes(1);
    expect(mockLockJournal).toHaveBeenCalledWith('unattended');
  });

  it('stops when the preference is turned off, and activity does not restart it', () => {
    renderWithI18n(() => <App />);
    flush();

    setPreferenceState({ ...DEFAULT_PREFERENCES, autoLockEnabled: false });
    flush();
    document.dispatchEvent(new KeyboardEvent('keydown'));
    vi.advanceTimersByTime(600_000);
    expect(mockLockJournal).not.toHaveBeenCalled();
  });

  it('does not run while the journal is locked', () => {
    mockAuthState.mockReturnValue('locked');
    renderWithI18n(() => <App />);
    flush();

    vi.advanceTimersByTime(600_000);
    expect(mockLockJournal).not.toHaveBeenCalled();
  });
});

describe('App — spellcheck wiring (TODO-0081, issue #227)', () => {
  it('pushes the current preference and UI language to the backend on mount', () => {
    setPreferenceState({ ...DEFAULT_PREFERENCES, enableSpellcheck: true, language: 'de' });

    renderWithI18n(() => <App />);

    expect(mockSetSpellcheckEnabled).toHaveBeenCalledTimes(1);
    expect(mockSetSpellcheckEnabled).toHaveBeenCalledWith(true, 'de');
  });

  it('re-applies when the preference is toggled off', () => {
    renderWithI18n(() => <App />);
    expect(mockSetSpellcheckEnabled).toHaveBeenCalledWith(true, 'en');

    setPreferenceState({ ...DEFAULT_PREFERENCES, enableSpellcheck: false });
    flush();

    expect(mockSetSpellcheckEnabled).toHaveBeenCalledTimes(2);
    expect(mockSetSpellcheckEnabled).toHaveBeenLastCalledWith(false, 'en');
  });

  it('re-applies when the UI language changes', () => {
    renderWithI18n(() => <App />);

    setPreferenceState({ ...DEFAULT_PREFERENCES, language: 'pt-BR' });
    flush();

    expect(mockSetSpellcheckEnabled).toHaveBeenLastCalledWith(true, 'pt-BR');
  });
});
