import { createSignal, createEffect, onCleanup, Show } from 'solid-js';
import type { Accessor } from 'solid-js';
import * as tauri from '../../../lib/tauri';
import { open } from '../../../lib/dialog';
import { mapTauriError } from '../../../lib/errors';
import { authState, authMethods } from '../../../state/auth';
import { confirmInApp } from '../../../state/confirm-dialog';
import { useI18n } from '../../../i18n';

type Proof = 'password' | 'keyFile' | 'none';

interface RotateMasterKeyFormProps {
  isOpen: Accessor<boolean>;
}

/**
 * Preferences → Security: replace the journal's master key. The backend picks the proof it
 * needs from the journal's slots; this form asks for the same one: the password when the
 * journal has one, else a registered key file, else nothing (local-only journal).
 */
export function RotateMasterKeyForm(props: RotateMasterKeyFormProps) {
  const t = useI18n();

  const [password, setPassword] = createSignal('');
  const [keyPath, setKeyPath] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [success, setSuccess] = createSignal(false);
  const [isSubmitting, setIsSubmitting] = createSignal(false);

  const proof = (): Proof => {
    const types = authMethods().map((m) => m.slot_type);
    if (types.includes('password')) return 'password';
    if (types.includes('keypair')) return 'keyFile';
    return 'none';
  };

  // Every async result carries the generation it started in; a reset drops late results.
  let generation = 0;
  const resetForm = () => {
    generation++;
    setPassword('');
    setKeyPath(null);
    setError(null);
    setSuccess(false);
  };
  onCleanup(() => generation++);

  createEffect(() => [props.isOpen(), authState(), proof()] as const, resetForm);

  const handleBrowseKeyFile = async () => {
    if (isSubmitting()) return;
    const token = generation;
    try {
      const selected = await open({
        title: t('prefs.security.keyFileProofLabel'),
        filters: [{ name: 'Key Files', extensions: ['key', 'txt'] }],
        multiple: false,
        directory: false,
      });
      if (token !== generation) return;
      if (selected && typeof selected === 'string') {
        setKeyPath(selected);
        setError(null);
      }
    } catch (err) {
      if (token !== generation) return;
      setError(mapTauriError(err, t));
    }
  };

  const handleRotate = async () => {
    if (isSubmitting()) return;
    setError(null);
    setSuccess(false);
    const method = proof();
    const pw = password();
    const path = keyPath();
    if (method === 'password' && !pw) {
      setError(t('prefs.security.rotateKeyPasswordRequired'));
      return;
    }
    if (method === 'keyFile' && !path) {
      setError(t('prefs.security.keyFileProofRequired'));
      return;
    }

    const token = generation;
    setIsSubmitting(true);
    try {
      const confirmed = await confirmInApp(t('prefs.security.rotateKeyConfirmMessage'), {
        title: t('prefs.security.rotateKeyConfirmTitle'),
        confirmLabel: t('prefs.security.rotateKeyConfirmButton'),
      });
      if (!confirmed || token !== generation) return;
      await tauri.rotateMasterKey(
        method === 'password' ? pw : null,
        method === 'keyFile' ? path : null,
      );
      if (token !== generation) return;
      resetForm();
      setSuccess(true);
    } catch (err) {
      if (token !== generation) return;
      setError(mapTauriError(err, t));
    } finally {
      // This request owns the flag, whatever reset happened meanwhile.
      setIsSubmitting(false);
    }
  };

  const keyFileName = () => {
    const path = keyPath();
    return path ? (path.split(/[\\/]/).pop() ?? path) : null;
  };

  return (
    <div>
      <h3 class="mb-3 text-sm font-medium text-primary">{t('prefs.security.rotateKeyTitle')}</h3>
      <p class="mb-4 text-xs leading-relaxed text-tertiary">{t('prefs.security.rotateKeyHint')}</p>

      <Show when={proof() === 'password'}>
        <div class="mb-4">
          <label for="rotateKeyPassword" class="mb-2 block text-sm font-medium text-secondary">
            {t('prefs.security.rotateKeyPasswordLabel')}
          </label>
          <input
            id="rotateKeyPassword"
            type="password"
            value={password()}
            disabled={isSubmitting()}
            onInput={(e) => setPassword(e.currentTarget.value)}
            class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
            placeholder={t('prefs.security.rotateKeyPasswordPlaceholder')}
          />
        </div>
      </Show>

      <Show when={proof() === 'keyFile'}>
        <div class="mb-4">
          <p class="mb-2 text-xs leading-relaxed text-tertiary">
            {t('prefs.security.rotateKeyKeyFileHint')}
          </p>
          <div class="flex items-center gap-2">
            <button
              type="button"
              onClick={handleBrowseKeyFile}
              disabled={isSubmitting()}
              class="border rounded-md px-3 py-2 text-sm font-medium bg-primary text-primary border-primary disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500 hover:bg-hover"
            >
              {t('prefs.security.keyFileProofBrowse')}
            </button>
            <span class="truncate text-sm text-secondary" data-testid="rotate-key-key-file">
              {keyFileName() ?? t('prefs.security.keyFileProofNone')}
            </span>
          </div>
        </div>
      </Show>

      <Show when={proof() === 'none'}>
        <p class="mb-4 text-xs leading-relaxed text-tertiary">
          {t('prefs.security.rotateKeyAutoHint')}
        </p>
      </Show>

      <Show when={error()}>
        <div class="mb-4 border rounded-md p-2 bg-error border-error" role="alert">
          <p class="text-sm text-error">{error()}</p>
        </div>
      </Show>
      {/* Persistent: the advice about older copies must stay readable, not flash and go. */}
      <Show when={success()}>
        <div
          class="mb-4 border rounded-md p-3 bg-success border-success"
          data-testid="rotate-key-success"
        >
          <p class="text-sm leading-relaxed text-success">{t('prefs.security.rotateKeySuccess')}</p>
        </div>
      </Show>

      <button
        type="button"
        onClick={handleRotate}
        disabled={isSubmitting()}
        class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
      >
        {isSubmitting() ? t('prefs.security.rotateKeyBusy') : t('prefs.security.rotateKeyButton')}
      </button>
    </div>
  );
}
