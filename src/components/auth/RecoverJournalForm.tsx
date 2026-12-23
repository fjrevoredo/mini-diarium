import { createSignal, onSettled, Show } from 'solid-js';
import * as tauri from '../../lib/tauri';
import type { JournalRecovery, SignInType } from '../../lib/tauri';
import { open, save } from '../../lib/dialog';
import { mapTauriError } from '../../lib/errors';
import { joinDialogPath, splitDialogPath } from '../../lib/native-path';
import { createLogger } from '../../lib/logger';
import { useI18n } from '../../i18n';
import { recoverJournal } from '../../state/journals';
import { refreshAuthState } from '../../state/auth';
import { isFlatpak } from '../../state/platform';
import { preferences } from '../../state/preferences';

const log = createLogger('RecoverJournal');
const DEFAULT_FILENAME = 'recovered-journal.db';

interface RecoverJournalFormProps {
  /** The backup file that the user selected. */
  source: string;
  onClose: () => void;
}

/** Turns a backup file into a new journal, for a user who does not have the journal itself. */
export default function RecoverJournalForm(props: RecoverJournalFormProps) {
  const t = useI18n();
  const [recovery, setRecovery] = createSignal<JournalRecovery | null>(null);
  const [isPreparing, setIsPreparing] = createSignal(true);
  const [isWorking, setIsWorking] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [name, setName] = createSignal('');
  const [dir, setDir] = createSignal('');
  const [filename, setFilename] = createSignal(DEFAULT_FILENAME);

  let mounted = true;
  // The copy that the backend keeps for this form. A plain variable, because the cleanup
  // must see it also when no signal update ran.
  let openToken: string | null = null;

  const discard = (token: string) =>
    tauri
      .cancelJournalRecovery(token)
      .catch((err) => log.error('Failed to discard the recovery copy:', err));

  const prepare = async (source: string) => {
    setIsPreparing(true);
    setError(null);
    try {
      const prepared = await tauri.prepareJournalRecovery(source);
      if (!mounted) {
        void discard(prepared.token);
        return;
      }
      openToken = prepared.token;
      setRecovery(prepared);
      if (isFlatpak()) {
        const defaultDir = await tauri.getDefaultJournalDir();
        if (mounted) setDir(defaultDir);
      }
    } catch (err) {
      if (mounted) setError(mapTauriError(err, t));
    } finally {
      if (mounted) setIsPreparing(false);
    }
  };

  onSettled(() => {
    void prepare(props.source);
    return () => {
      mounted = false;
      if (openToken) void discard(openToken);
    };
  });

  const handleSelectOther = async () => {
    const selected = await open({
      filters: [{ name: 'Database Files', extensions: ['db'] }],
      multiple: false,
      directory: false,
      title: t('auth.recover.selectFileTitle'),
    });
    if (mounted && typeof selected === 'string') await prepare(selected);
  };

  const handleChooseLocation = async () => {
    setError(null);
    try {
      const folder = dir() || (await tauri.getDefaultJournalDir());
      const selected = await save({
        defaultPath: joinDialogPath(folder, filename()),
        filters: [{ name: 'Database Files', extensions: ['db'] }],
        title: t('auth.recover.saveDialogTitle'),
      });
      if (!selected || !mounted) return;
      const target = splitDialogPath(selected);
      setDir(target.dir);
      setFilename(target.filename || DEFAULT_FILENAME);
    } catch (err) {
      if (mounted) setError(mapTauriError(err, t));
    }
  };

  const handleSubmit = async () => {
    const token = openToken;
    const folder = dir();
    if (!token || !folder || isWorking()) return;
    const journalName = name().trim();
    if (!journalName) {
      setError(t('auth.picker.nameRequired'));
      return;
    }
    setError(null);
    setIsWorking(true);
    try {
      await recoverJournal(token, journalName, folder, filename().trim() || DEFAULT_FILENAME);
      openToken = null;
      await refreshAuthState();
      if (mounted) props.onClose();
    } catch (err) {
      if (mounted) setError(mapTauriError(err, t));
    } finally {
      if (mounted) setIsWorking(false);
    }
  };

  const madeOn = (iso: string | null) => {
    if (!iso) return t('auth.recover.dateUnknown');
    const when = new Date(iso).toLocaleString(preferences().language || 'en', {
      dateStyle: 'medium',
      timeStyle: 'short',
    });
    return t('auth.recover.madeOn', { when });
  };

  const methodName = (type: SignInType) => {
    switch (type) {
      case 'password':
        return t('prefs.security.password');
      case 'keypair':
        return t('prefs.security.keyFile');
      default:
        return t('auth.recover.signInDevice');
    }
  };

  const inputClass =
    'w-full rounded-md border border-primary px-3 py-2 text-sm text-primary bg-primary focus:outline-none focus:ring-2 focus:ring-blue-500';
  const secondaryButton =
    'rounded-md border border-primary px-3 py-1.5 text-xs font-medium text-secondary hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed';

  return (
    <form
      class="space-y-3"
      data-testid="recover-journal-form"
      onSubmit={(e) => {
        e.preventDefault();
        void handleSubmit();
      }}
    >
      <p class="text-xs font-medium text-secondary">{t('auth.recover.title')}</p>
      <Show when={error()}>
        <p role="alert" class="rounded-md bg-error p-3 text-sm text-error">
          {error()}
        </p>
      </Show>
      <Show when={isPreparing()}>
        <p role="status" class="text-sm text-secondary">
          {t('auth.recover.checking')}
        </p>
      </Show>
      <Show when={!isPreparing() && !recovery()}>
        <button type="button" class={secondaryButton} onClick={() => void handleSelectOther()}>
          {t('common.browseDotDotDot')}
        </button>
      </Show>
      <Show when={!isPreparing() && recovery()}>
        {(info) => (
          <>
            <div class="rounded-md bg-tertiary p-3 space-y-1" data-testid="recover-journal-info">
              <p class="text-sm font-medium text-primary">{madeOn(info().created_at)}</p>
              <p class="text-xs text-secondary">
                {t('auth.recover.signInWith', {
                  methods: info().sign_in_types.map(methodName).join(', '),
                })}
              </p>
              <Show when={info().require_all_auth}>
                <p class="text-xs text-secondary">{t('auth.prompt.multiAuthNote')}</p>
              </Show>
              <Show when={info().sign_in_types.some((type) => type !== 'auto')}>
                <p class="text-xs text-secondary">{t('auth.recover.oldCredentialsHint')}</p>
              </Show>
              <p class="text-xs text-secondary">{t('auth.recover.newFileHint')}</p>
            </div>
            <label class="block text-xs font-medium text-secondary">
              {t('auth.picker.nameLabel')}
              <input
                type="text"
                value={name()}
                onInput={(e) => setName(e.currentTarget.value)}
                class={`mt-1 ${inputClass}`}
                placeholder={t('auth.picker.namePlaceholder')}
                data-testid="recover-journal-name"
              />
            </label>
            <Show
              when={isFlatpak()}
              fallback={
                <button
                  type="button"
                  class={secondaryButton}
                  disabled={isWorking()}
                  onClick={() => void handleChooseLocation()}
                  data-testid="recover-journal-location"
                >
                  {t('auth.recover.chooseLocation')}
                </button>
              }
            >
              <label class="block text-xs font-medium text-secondary">
                {t('auth.picker.filenameLabel')}
                <input
                  type="text"
                  value={filename()}
                  onInput={(e) => setFilename(e.currentTarget.value)}
                  class={`mt-1 ${inputClass}`}
                />
              </label>
            </Show>
            <Show when={dir()}>
              <p class="text-xs text-tertiary font-mono break-all">
                {joinDialogPath(dir(), filename())}
              </p>
            </Show>
          </>
        )}
      </Show>
      <div class="flex gap-2">
        <Show when={recovery()}>
          <button
            type="submit"
            disabled={isWorking() || isPreparing() || !dir()}
            class="rounded-md interactive-primary px-4 py-2 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
            data-testid="recover-journal-submit"
          >
            {isWorking() ? t('auth.recover.working') : t('auth.recover.submit')}
          </button>
        </Show>
        <button
          type="button"
          disabled={isWorking()}
          onClick={() => props.onClose()}
          class="rounded-md border border-primary px-4 py-2 text-sm font-medium text-secondary hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50"
        >
          {t('common.cancel')}
        </button>
      </div>
    </form>
  );
}
