import { createSignal, createEffect, onCleanup, Show } from 'solid-js';
import type { Accessor } from 'solid-js';
import { PasswordStrengthIndicator } from '../../auth/PasswordStrengthIndicator';
import * as tauri from '../../../lib/tauri';
import { open } from '../../../lib/dialog';
import { mapTauriError } from '../../../lib/errors';
import { createLogger } from '../../../lib/logger';
import { authState, authMethods } from '../../../state/auth';
import { activeJournalId } from '../../../state/journals';
import { useI18n } from '../../../i18n';

const log = createLogger('ChangePasswordForm');

type ProofMethod = 'password' | 'keyFile';

interface ChangePasswordFormProps {
  isOpen: Accessor<boolean>;
  /** The Require All Authentication Methods toggle. A change resets the form and re-queries eligibility. */
  requireAllAuth?: Accessor<boolean>;
}

export function ChangePasswordForm(props: ChangePasswordFormProps) {
  const t = useI18n();

  const [proofMethod, setProofMethod] = createSignal<ProofMethod>('password');
  const [oldPassword, setOldPassword] = createSignal('');
  const [keyPath, setKeyPath] = createSignal<string | null>(null);
  const [newPassword, setNewPassword] = createSignal('');
  const [confirmPassword, setConfirmPassword] = createSignal('');
  const [passwordError, setPasswordError] = createSignal<string | null>(null);
  const [passwordSuccess, setPasswordSuccess] = createSignal(false);
  const [isSubmitting, setIsSubmitting] = createSignal(false);
  // Only a resolved `true` from the session-bound query shows the key-file option.
  const [canUseKeyFile, setCanUseKeyFile] = createSignal(false);

  // Every async result (picker, submission) carries the generation it started in. A reset
  // bumps it, so a late result from a closed form or an earlier session is dropped.
  let generation = 0;
  let eligibilityRequest = 0;

  // A reset clears the fields but never `isSubmitting`: that flag belongs to the request in
  // flight, and only that request's `finally` clears it. Otherwise a reset during a pending
  // request would allow a second, concurrent submission.
  const resetForm = (method: ProofMethod) => {
    generation++;
    setProofMethod(method);
    setOldPassword('');
    setKeyPath(null);
    setNewPassword('');
    setConfirmPassword('');
    setPasswordError(null);
    setPasswordSuccess(false);
  };

  // The key-file flow is usable only while the latest eligibility answer is `true`. During a
  // refresh, or after it fails, the picker and the submit button stay disabled.
  const keyFileUsable = () => proofMethod() === 'keyFile' && canUseKeyFile();

  // Drop every late result once the form is gone.
  onCleanup(() => {
    generation++;
    eligibilityRequest++;
  });

  // Reset on open/close, lock or unlock, journal switch, and a policy toggle.
  createEffect(
    () => [props.isOpen(), authState(), activeJournalId(), props.requireAllAuth?.()] as const,
    () => {
      resetForm('password');
      setCanUseKeyFile(false);
    },
  );

  // Eligibility also follows the registered methods (a key file added or removed).
  createEffect(
    () =>
      [
        props.isOpen(),
        authState(),
        activeJournalId(),
        props.requireAllAuth?.(),
        authMethods(),
      ] as const,
    ([isOpen, state]) => {
      const request = ++eligibilityRequest;
      setCanUseKeyFile(false);
      if (!isOpen || state !== 'unlocked') return;
      tauri
        .canReplacePasswordWithKeyFile()
        .then((allowed) => {
          if (request !== eligibilityRequest) return;
          setCanUseKeyFile(allowed);
          if (!allowed && proofMethod() === 'keyFile') resetForm('password');
        })
        .catch((err) => {
          if (request !== eligibilityRequest) return;
          log.error('Failed to check key-file password replacement:', err);
          if (proofMethod() === 'keyFile') resetForm('password');
        });
    },
  );

  const chooseProofMethod = (method: ProofMethod) => {
    if (method !== proofMethod()) resetForm(method);
  };

  const handleBrowseKeyFile = async () => {
    if (!keyFileUsable() || isSubmitting()) return;
    const token = generation;
    try {
      const selected = await open({
        title: t('prefs.security.keyFileProofLabel'),
        filters: [{ name: 'Key Files', extensions: ['key', 'txt'] }],
        multiple: false,
        directory: false,
      });
      if (token !== generation || !keyFileUsable()) return;
      if (selected && typeof selected === 'string') {
        setKeyPath(selected);
        setPasswordError(null);
      }
    } catch (err) {
      if (token !== generation) return;
      setPasswordError(mapTauriError(err, t));
    }
  };

  const handlePasswordChange = async () => {
    if (isSubmitting()) return;
    setPasswordError(null);
    setPasswordSuccess(false);

    const method = proofMethod();
    const path = keyPath();
    if (method === 'keyFile' && !canUseKeyFile()) return;
    if (method === 'keyFile' && !path) {
      setPasswordError(t('prefs.security.keyFileProofRequired'));
      return;
    }
    if ((method === 'password' && !oldPassword()) || !newPassword() || !confirmPassword()) {
      setPasswordError(t('prefs.security.allFieldsRequired'));
      return;
    }
    if (newPassword() !== confirmPassword()) {
      setPasswordError(t('prefs.security.passwordsMismatch'));
      return;
    }

    const token = generation;
    setIsSubmitting(true);
    try {
      if (method === 'keyFile' && path) {
        await tauri.replacePasswordWithKeyFile(path, newPassword());
      } else {
        await tauri.changePassword(oldPassword(), newPassword());
      }
      if (token !== generation) return;
      resetForm('password');
      setPasswordSuccess(true);
      setTimeout(() => setPasswordSuccess(false), 3000);
    } catch (err) {
      if (token !== generation) return;
      setPasswordError(mapTauriError(err, t));
    } finally {
      // Always: this request owned the flag, whatever reset happened meanwhile.
      setIsSubmitting(false);
    }
  };

  const keyFileName = () => {
    const path = keyPath();
    return path ? (path.split(/[\\/]/).pop() ?? path) : null;
  };

  return (
    <div>
      <h3 class="mb-3 text-sm font-medium text-primary">
        {t('prefs.security.changePasswordTitle')}
      </h3>

      {/* Persistent, not the auto-dismissing success toast below — a disclosure about your
          existing backups needs to actually be read, not flash for three seconds. */}
      <div
        class="mb-4 border rounded-md p-3 bg-tertiary border-primary"
        data-testid="change-password-snapshot-warning"
      >
        <p class="text-xs leading-relaxed text-secondary">
          {t('prefs.security.changePasswordSnapshotWarning')}
        </p>
      </div>

      <Show when={canUseKeyFile()}>
        <fieldset class="mb-4" data-testid="change-password-proof-method">
          <legend class="mb-2 block text-sm font-medium text-secondary">
            {t('prefs.security.proofMethodLabel')}
          </legend>
          <div class="flex flex-wrap gap-4">
            <label class="flex items-center gap-2 text-sm text-secondary">
              <input
                type="radio"
                name="change-password-proof"
                checked={proofMethod() === 'password'}
                disabled={isSubmitting()}
                onChange={() => chooseProofMethod('password')}
              />
              {t('prefs.security.proofCurrentPassword')}
            </label>
            <label class="flex items-center gap-2 text-sm text-secondary">
              <input
                type="radio"
                name="change-password-proof"
                checked={proofMethod() === 'keyFile'}
                disabled={isSubmitting()}
                onChange={() => chooseProofMethod('keyFile')}
              />
              {t('prefs.security.proofKeyFile')}
            </label>
          </div>
        </fieldset>
      </Show>

      <Show
        when={proofMethod() === 'keyFile'}
        fallback={
          <div class="mb-4">
            <label class="mb-2 block text-sm font-medium text-secondary">
              {t('prefs.security.currentPasswordLabel2')}
            </label>
            <input
              type="password"
              value={oldPassword()}
              onInput={(e) => setOldPassword(e.currentTarget.value)}
              class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
              placeholder={t('prefs.security.currentPasswordPlaceholder2')}
            />
          </div>
        }
      >
        <div class="mb-4">
          <p class="mb-2 text-xs leading-relaxed text-tertiary">
            {t('prefs.security.keyFileProofHint')}
          </p>
          <div class="flex items-center gap-2">
            <button
              type="button"
              onClick={handleBrowseKeyFile}
              disabled={isSubmitting() || !keyFileUsable()}
              class="border rounded-md px-3 py-2 text-sm font-medium bg-primary text-primary border-primary disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500 hover:bg-hover"
            >
              {t('prefs.security.keyFileProofBrowse')}
            </button>
            <span class="truncate text-sm text-secondary" data-testid="change-password-key-file">
              {keyFileName() ?? t('prefs.security.keyFileProofNone')}
            </span>
          </div>
        </div>
      </Show>

      <div class="mb-4">
        <label for="newPassword" class="mb-2 block text-sm font-medium text-secondary">
          {t('prefs.security.newPasswordLabel')}{' '}
          <span class="text-xs text-tertiary">{t('prefs.security.newPasswordHint')}</span>
        </label>
        <input
          id="newPassword"
          type="password"
          value={newPassword()}
          onInput={(e) => setNewPassword(e.currentTarget.value)}
          class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
          placeholder={t('prefs.security.newPasswordPlaceholder')}
        />
        <PasswordStrengthIndicator password={newPassword()} />
      </div>

      <div class="mb-4">
        <label class="mb-2 block text-sm font-medium text-secondary">
          {t('prefs.security.confirmNewPasswordLabel')}
        </label>
        <input
          type="password"
          value={confirmPassword()}
          onInput={(e) => setConfirmPassword(e.currentTarget.value)}
          class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
          placeholder={t('prefs.security.confirmNewPasswordPlaceholder')}
        />
      </div>

      <Show when={passwordError()}>
        <div class="mb-4 border rounded-md p-2 bg-error border-error">
          <p class="text-sm text-error">{passwordError()}</p>
        </div>
      </Show>
      <Show when={passwordSuccess()}>
        <div class="mb-4 border rounded-md p-2 bg-success border-success">
          <p class="text-sm text-success">{t('prefs.security.changePasswordSuccess')}</p>
        </div>
      </Show>

      <button
        type="button"
        onClick={handlePasswordChange}
        disabled={isSubmitting() || (proofMethod() === 'keyFile' && !canUseKeyFile())}
        class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
      >
        {t('prefs.security.changePasswordButton')}
      </button>
    </div>
  );
}
