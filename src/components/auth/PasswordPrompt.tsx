import { createSignal, Show, For, onSettled } from 'solid-js';
import {
  unlockJournal,
  unlockWithKeypair,
  unlockAllMethods,
  goToJournalPicker,
  unlockJournalAutoProtected,
  lockNotice,
} from '../../state/auth';
import { interruptedJob } from '../../state/jobs';
import { journals, activeJournalId } from '../../state/journals';
import { open } from '../../lib/dialog';
import { useI18n } from '../../i18n';
import { peekAuthSlotTypes, type JournalPeek, type MultiAuthCredential } from '../../lib/tauri';
import { mapTauriError } from '../../lib/errors';
import PreAuthTools from './PreAuthTools';
import Wordmark from '../brand/Wordmark';

type UnlockMode = 'password' | 'keyfile';

export default function PasswordPrompt() {
  const t = useI18n();

  const [mode, setMode] = createSignal<UnlockMode>('password');
  const [password, setPassword] = createSignal('');
  const [keyFilePath, setKeyFilePath] = createSignal('');
  const [error, setError] = createSignal<string | null>(null);
  const [isUnlocking, setIsUnlocking] = createSignal(false);
  const [journalPeek, setJournalPeek] = createSignal<JournalPeek | null>(null);
  const [keypairPaths, setKeypairPaths] = createSignal<Record<number, string>>({});
  const [isLoadingSlots, setIsLoadingSlots] = createSignal(false);

  const activeJournalName = () => journals().find((j) => j.id === activeJournalId())?.name ?? null;
  const isAutoProtected = () =>
    journals().find((j) => j.id === activeJournalId())?.auto_protected ?? false;
  const requiresAllAuth = () => journalPeek()?.require_all_auth ?? false;
  const multiAuthSlots = () => journalPeek()?.slots ?? [];

  onSettled(() => {
    void (async () => {
      if (!isAutoProtected()) {
        setIsLoadingSlots(true);
        try {
          setJournalPeek(await peekAuthSlotTypes());
        } catch (err) {
          setError(mapTauriError(err, t));
        } finally {
          setIsLoadingSlots(false);
        }
      }
    })();
  });

  const handleAutoUnlock = async () => {
    setError(null);
    try {
      setIsUnlocking(true);
      await unlockJournalAutoProtected();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(message);
    } finally {
      setIsUnlocking(false);
    }
  };

  const handlePasswordSubmit = async (e: Event) => {
    e.preventDefault();
    setError(null);

    const pwd = password();
    if (!pwd) {
      setError(t('auth.prompt.passwordRequired'));
      return;
    }

    try {
      setIsUnlocking(true);
      await unlockJournal(pwd);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(message);
      setPassword('');
    } finally {
      setIsUnlocking(false);
    }
  };

  const handlePickKeyFile = async () => {
    try {
      const selected = await open({
        title: t('auth.prompt.keyFileLabel'),
        filters: [{ name: 'Key Files', extensions: ['key', 'txt', '*'] }],
        multiple: false,
        directory: false,
      });
      if (selected && typeof selected === 'string') {
        setKeyFilePath(selected);
        setError(null);
      }
    } catch {
      setError(t('auth.prompt.openFilePickerError'));
    }
  };

  const handlePickKeyFileForSlot = async (slotId: number) => {
    try {
      const selected = await open({
        title: t('auth.prompt.keyFileLabel'),
        filters: [{ name: 'Key Files', extensions: ['key', 'txt', '*'] }],
        multiple: false,
        directory: false,
      });
      if (selected && typeof selected === 'string') {
        setKeypairPaths((prev) => ({ ...prev, [slotId]: selected }));
        setError(null);
      }
    } catch {
      setError(t('auth.prompt.openFilePickerError'));
    }
  };

  const allMultiAuthFilled = () => {
    const slots = multiAuthSlots();
    if (slots.length === 0) return false;
    const paths = keypairPaths();
    return slots.every((slot) => {
      if (slot.slot_type === 'password') return !!password();
      if (slot.slot_type === 'keypair') return !!paths[slot.id];
      return true;
    });
  };

  const handleMultiAuthSubmit = async (e: Event) => {
    e.preventDefault();
    setError(null);

    if (!allMultiAuthFilled()) {
      setError(t('auth.prompt.multiAuthAllRequired'));
      return;
    }

    const credentials: MultiAuthCredential[] = multiAuthSlots().map((slot) =>
      slot.slot_type === 'password'
        ? { type: 'password', value: password() }
        : { type: 'keypair', key_path: keypairPaths()[slot.id] },
    );

    try {
      setIsUnlocking(true);
      await unlockAllMethods(credentials);
    } catch (err) {
      setError(mapTauriError(err, t));
    } finally {
      setIsUnlocking(false);
    }
  };

  const handleKeyFileSubmit = async (e: Event) => {
    e.preventDefault();
    setError(null);

    const path = keyFilePath();
    if (!path) {
      setError(t('auth.prompt.selectKeyFileError'));
      return;
    }

    try {
      setIsUnlocking(true);
      await unlockWithKeypair(path);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(message);
    } finally {
      setIsUnlocking(false);
    }
  };

  return (
    <div class="flex flex-col h-full items-center bg-tertiary px-4 py-6">
      <div class="my-auto w-full max-w-md">
        <div class="rounded-lg bg-primary px-8 py-8 shadow-lg">
          <div class="mb-3 flex justify-center">
            <img src="/logo-transparent.svg" alt="" class="h-16 w-16 rounded-xl" />
          </div>
          <h1 class="mb-3 flex justify-center text-primary">
            <Wordmark class="h-8" label={t('auth.prompt.title')} />
          </h1>
          <Show
            when={activeJournalName()}
            fallback={
              <p class="mb-2 text-center text-sm text-secondary">
                {t('auth.prompt.unlockFallback')}
              </p>
            }
          >
            <p class="mb-2 text-center text-sm text-secondary">
              {t('auth.prompt.unlockPrefix')}{' '}
              <span class="font-medium text-primary">{activeJournalName()}</span>
            </p>
          </Show>

          <div class="mb-4 text-center">
            <button
              type="button"
              onClick={() => goToJournalPicker()}
              disabled={isUnlocking()}
              class="text-sm text-tertiary hover:text-secondary underline focus:outline-none disabled:opacity-50"
            >
              {t('auth.prompt.backToJournals')}
            </button>
          </div>

          <Show when={lockNotice() === 'save-unconfirmed'}>
            <output class="block mb-4 rounded-md bg-warning p-3 text-sm text-warning">
              {t('errors.saveUnconfirmed')}
            </output>
          </Show>

          <Show when={lockNotice() === 'background-task-failed'}>
            <output class="block mb-4 rounded-md bg-warning p-3 text-sm text-warning">
              {t('errors.backgroundTaskFailed')}
            </output>
          </Show>

          <Show when={interruptedJob()}>
            {(kind) => (
              <output
                data-testid="interrupted-job-notice"
                class="block mb-4 rounded-md bg-warning p-3 text-sm text-warning"
              >
                {kind() === 'import' ? t('jobs.importInterrupted') : t('jobs.exportInterrupted')}
              </output>
            )}
          </Show>

          {/* Auto-protected journal: button-only unlock (no password input) */}
          <Show when={isAutoProtected()}>
            <div class="space-y-4">
              <Show when={error()}>
                <div role="alert" class="rounded-md bg-error p-3">
                  <p class="text-sm text-error">{error()}</p>
                </div>
              </Show>
              <button
                type="button"
                data-testid="unlock-journal-button"
                disabled={isUnlocking()}
                onClick={handleAutoUnlock}
                class="w-full rounded-md interactive-primary px-4 py-3 font-medium transition-colors focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
              >
                {isUnlocking() ? t('auth.prompt.unlocking') : t('auth.prompt.unlockButton')}
              </button>
            </div>
          </Show>

          {/* Multi-auth combined form — slot-driven */}
          <Show when={requiresAllAuth() && !isAutoProtected()}>
            <Show when={isLoadingSlots()}>
              <p class="text-sm text-secondary text-center py-4">{t('auth.prompt.unlocking')}</p>
            </Show>

            <Show when={!isLoadingSlots() && multiAuthSlots().length === 0}>
              <div role="alert" class="rounded-md bg-error p-3">
                <p class="text-sm text-error">{t('auth.prompt.multiAuthLoadError')}</p>
              </div>
            </Show>

            <Show when={!isLoadingSlots() && multiAuthSlots().length > 0}>
              <form onSubmit={handleMultiAuthSubmit} class="space-y-6">
                <p class="text-sm text-secondary text-center">{t('auth.prompt.multiAuthNote')}</p>

                <For each={multiAuthSlots()}>
                  {(slot) => (
                    <div>
                      <Show when={slot.slot_type === 'password'}>
                        <label
                          for={`slot-${slot.id}`}
                          class="mb-2 block text-sm font-medium text-secondary"
                        >
                          {t('auth.prompt.passwordLabel')}
                        </label>
                        <input
                          id={`slot-${slot.id}`}
                          type="password"
                          data-testid="password-unlock-input"
                          value={password()}
                          onInput={(e) => setPassword(e.currentTarget.value)}
                          disabled={isUnlocking()}
                          autofocus
                          class="w-full rounded-md border border-primary bg-primary px-4 py-2 text-primary focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:bg-tertiary"
                          placeholder={t('auth.prompt.passwordPlaceholder')}
                          autocomplete="current-password"
                        />
                      </Show>

                      <Show when={slot.slot_type === 'keypair'}>
                        <label class="mb-2 block text-sm font-medium text-secondary">
                          {slot.label}
                        </label>
                        <div class="flex gap-2">
                          <input
                            type="text"
                            value={keypairPaths()[slot.id] ?? ''}
                            readonly
                            class="flex-1 rounded-md border border-primary px-4 py-2 text-primary bg-tertiary text-sm"
                            placeholder={t('auth.prompt.keyFilePlaceholder')}
                          />
                          <button
                            type="button"
                            onClick={() => handlePickKeyFileForSlot(slot.id)}
                            disabled={isUnlocking()}
                            aria-label={t('auth.prompt.keyFileBrowseAria')}
                            class="rounded-md border border-primary px-3 py-2 text-sm font-medium text-secondary hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50"
                          >
                            {t('common.browse')}
                          </button>
                        </div>
                      </Show>
                    </div>
                  )}
                </For>

                <Show when={error()}>
                  <div role="alert" class="rounded-md bg-error p-3">
                    <p class="text-sm text-error">{error()}</p>
                  </div>
                </Show>

                <button
                  type="submit"
                  data-testid="unlock-journal-button"
                  disabled={isUnlocking() || !allMultiAuthFilled()}
                  class="w-full rounded-md interactive-primary px-4 py-3 font-medium transition-colors focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
                >
                  {isUnlocking() ? t('auth.prompt.unlocking') : t('auth.prompt.unlockButton')}
                </button>
              </form>
            </Show>
          </Show>

          {/* Password / key-file journal: mode toggle + form */}
          <Show when={!requiresAllAuth() && !isAutoProtected()}>
            <div
              class="mb-6 flex rounded-md border border-primary overflow-hidden"
              role="group"
              aria-label={t('auth.prompt.unlockMethodAria')}
            >
              <button
                type="button"
                onClick={() => {
                  setMode('password');
                  setError(null);
                }}
                aria-pressed={mode() === 'password' ? 'true' : 'false'}
                class={`flex-1 px-3 py-2 text-sm font-medium transition-colors ${
                  mode() === 'password'
                    ? 'interactive-primary'
                    : 'bg-primary text-secondary hover:bg-hover'
                }`}
              >
                {t('auth.prompt.passwordMode')}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMode('keyfile');
                  setError(null);
                }}
                aria-pressed={mode() === 'keyfile' ? 'true' : 'false'}
                class={`flex-1 px-3 py-2 text-sm font-medium transition-colors ${
                  mode() === 'keyfile'
                    ? 'interactive-primary'
                    : 'bg-primary text-secondary hover:bg-hover'
                }`}
              >
                {t('auth.prompt.keyFileMode')}
              </button>
            </div>

            {/* Password form */}
            <Show when={mode() === 'password'}>
              <form onSubmit={handlePasswordSubmit} class="space-y-6">
                <div>
                  <label for="password" class="mb-2 block text-sm font-medium text-secondary">
                    {t('auth.prompt.passwordLabel')}
                  </label>
                  <input
                    id="password"
                    type="password"
                    data-testid="password-unlock-input"
                    value={password()}
                    onInput={(e) => setPassword(e.currentTarget.value)}
                    disabled={isUnlocking()}
                    autofocus
                    class="w-full rounded-md border border-primary bg-primary px-4 py-2 text-primary focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:bg-tertiary"
                    placeholder={t('auth.prompt.passwordPlaceholder')}
                    autocomplete="current-password"
                  />
                </div>

                <Show when={error()}>
                  <div role="alert" class="rounded-md bg-error p-3">
                    <p class="text-sm text-error">{error()}</p>
                  </div>
                </Show>

                <button
                  type="submit"
                  data-testid="unlock-journal-button"
                  disabled={isUnlocking()}
                  class="w-full rounded-md interactive-primary px-4 py-3 font-medium transition-colors focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
                >
                  {isUnlocking() ? t('auth.prompt.unlocking') : t('auth.prompt.unlockButton')}
                </button>
              </form>
            </Show>

            {/* Key file form */}
            <Show when={mode() === 'keyfile'}>
              <form onSubmit={handleKeyFileSubmit} class="space-y-6">
                <div>
                  <label class="mb-2 block text-sm font-medium text-secondary">
                    {t('auth.prompt.keyFileLabel')}
                  </label>
                  <div class="flex gap-2">
                    <input
                      type="text"
                      value={keyFilePath()}
                      readonly
                      class="flex-1 rounded-md border border-primary px-4 py-2 text-primary bg-tertiary text-sm"
                      placeholder={t('auth.prompt.keyFilePlaceholder')}
                    />
                    <button
                      type="button"
                      onClick={handlePickKeyFile}
                      disabled={isUnlocking()}
                      aria-label={t('auth.prompt.keyFileBrowseAria')}
                      class="rounded-md border border-primary px-3 py-2 text-sm font-medium text-secondary hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50"
                    >
                      {t('common.browse')}
                    </button>
                  </div>
                  <p class="mt-1 text-xs text-tertiary">{t('auth.prompt.keyFileHint')}</p>
                </div>

                <Show when={error()}>
                  <div role="alert" class="rounded-md bg-error p-3">
                    <p class="text-sm text-error">{error()}</p>
                  </div>
                </Show>

                <button
                  type="submit"
                  disabled={isUnlocking() || !keyFilePath()}
                  class="w-full rounded-md interactive-primary px-4 py-3 font-medium transition-colors focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
                >
                  {isUnlocking() ? t('auth.prompt.unlocking') : t('auth.prompt.unlockWithKeyFile')}
                </button>
              </form>
            </Show>
          </Show>

          {/* Reachable without a key — and most needed when the journal will not open. */}
          <PreAuthTools />
        </div>
      </div>
    </div>
  );
}
