import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen } from '@solidjs/testing-library';
import { fireEvent } from '../../../test/fire-event';
import { createSignal, flush } from 'solid-js';
import type { Accessor } from 'solid-js';
import { renderWithI18n } from '../../../test/i18n-test-utils';
import { ChangePasswordForm } from './ChangePasswordForm';
import * as authStateModule from '../../../state/auth';
import * as journalsModule from '../../../state/journals';

const { mockChangePassword, mockReplacePassword, mockCanReplace, mockOpen } = vi.hoisted(() => ({
  mockChangePassword: vi.fn((_old: string, _new: string) => Promise.resolve()),
  mockReplacePassword: vi.fn((_path: string, _new: string) => Promise.resolve()),
  mockCanReplace: vi.fn(() => Promise.resolve(false)),
  mockOpen: vi.fn((_options?: unknown) => Promise.resolve(null as string | null)),
}));

vi.mock('../../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri');
  return {
    ...actual,
    changePassword: mockChangePassword,
    replacePasswordWithKeyFile: mockReplacePassword,
    canReplacePasswordWithKeyFile: mockCanReplace,
  };
});

vi.mock('../../../lib/dialog', () => ({ open: mockOpen }));

// Real signals, so a test can lock the journal, switch journals, or change the methods.
vi.mock('../../../state/auth', async () => {
  const { createSignal } = await import('solid-js');
  const [authState, setAuthState] = createSignal<string>('unlocked');
  const [authMethods, setAuthMethods] = createSignal<unknown[]>([]);
  return { authState, setAuthState, authMethods, setAuthMethods };
});
vi.mock('../../../state/journals', async () => {
  const { createSignal } = await import('solid-js');
  const [activeJournalId, setActiveJournalId] = createSignal<string | null>('j1');
  return { activeJournalId, setActiveJournalId };
});

type Settable<T> = { [K in keyof T]: T[K] } & Record<string, (v: unknown) => void>;
const authControls = authStateModule as unknown as Settable<typeof authStateModule>;
const journalControls = journalsModule as unknown as Settable<typeof journalsModule>;

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function renderForm(requireAllAuth?: Accessor<boolean>) {
  const [isOpen, setIsOpen] = createSignal(true);
  const result = renderWithI18n(() => (
    <ChangePasswordForm isOpen={isOpen} requireAllAuth={requireAllAuth} />
  ));
  return { ...result, setIsOpen };
}

function fillField(placeholder: string, value: string) {
  fireEvent.input(screen.getByPlaceholderText(placeholder), { target: { value } });
}

function fillNewPassword(value = 'newpass', confirm = value) {
  fillField('Enter new password', value);
  fillField('Confirm new password', confirm);
}

const submit = () => fireEvent.click(screen.getByRole('button', { name: 'Change Password' }));
const keyFileRadio = () => screen.queryByRole('radio', { name: 'Registered key file' });

async function chooseKeyFile(path = 'C:/keys/journal.key') {
  await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
  fireEvent.click(keyFileRadio()!);
  mockOpen.mockResolvedValueOnce(path);
  fireEvent.click(screen.getByRole('button', { name: 'Choose Key File' }));
  await vi.waitFor(() => expect(screen.getByText(path.split('/').pop()!)).toBeInTheDocument());
}

describe('ChangePasswordForm', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockChangePassword.mockResolvedValue(undefined);
    mockReplacePassword.mockResolvedValue(undefined);
    mockCanReplace.mockResolvedValue(false);
    mockOpen.mockResolvedValue(null);
    authControls.setAuthState('unlocked');
    authControls.setAuthMethods([]);
    journalControls.setActiveJournalId('j1');
  });

  it('shows the persistent snapshot-credential warning unconditionally', () => {
    renderForm();
    expect(
      screen.getByText(
        'Backups taken before this change will still require your current (old) password to open. Keep it somewhere safe, or take a fresh backup right after changing your password.',
      ),
    ).toBeInTheDocument();
  });

  it('shows error when any field is empty', async () => {
    renderForm();
    submit();
    await vi.waitFor(() => {
      expect(screen.getByText('All fields are required')).toBeInTheDocument();
    });
    expect(mockChangePassword).not.toHaveBeenCalled();
  });

  it('shows mismatch error when new and confirm passwords differ', async () => {
    renderForm();
    fillField('Enter current password', 'oldpass');
    fillNewPassword('newpass1', 'newpass2');
    submit();
    await vi.waitFor(() => {
      expect(screen.getByText('New passwords do not match')).toBeInTheDocument();
    });
    expect(mockChangePassword).not.toHaveBeenCalled();
  });

  it('calls changePassword with correct args, shows success, and clears fields', async () => {
    renderForm();
    fillField('Enter current password', 'oldpass');
    fillNewPassword('newpass');
    submit();

    await vi.waitFor(() => {
      expect(screen.getByText('Password changed successfully!')).toBeInTheDocument();
    });
    expect(mockChangePassword).toHaveBeenCalledWith('oldpass', 'newpass');

    const oldInput = screen.getByPlaceholderText('Enter current password') as HTMLInputElement;
    const newInput = screen.getByPlaceholderText('Enter new password') as HTMLInputElement;
    const confirmInput = screen.getByPlaceholderText('Confirm new password') as HTMLInputElement;
    expect(oldInput.value).toBe('');
    expect(newInput.value).toBe('');
    expect(confirmInput.value).toBe('');
  });

  it('shows error banner when changePassword rejects', async () => {
    // "wrong password" is sanitised by mapTauriError to the i18n key errors.incorrectPassword.
    mockChangePassword.mockRejectedValueOnce(new Error('wrong password'));
    renderForm();
    fillField('Enter current password', 'wrongpass');
    fillNewPassword('newpass');
    submit();
    await vi.waitFor(() => {
      expect(screen.getByText('Incorrect password.')).toBeInTheDocument();
    });
    expect(mockChangePassword).toHaveBeenCalledOnce();
  });

  describe('key-file proof', () => {
    it('hides the key-file option while eligibility loads, and when it resolves false', async () => {
      const pending = deferred<boolean>();
      mockCanReplace.mockReturnValueOnce(pending.promise);
      renderForm();
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalled());
      expect(keyFileRadio()).not.toBeInTheDocument();
      pending.resolve(false);
      await Promise.resolve();
      expect(keyFileRadio()).not.toBeInTheDocument();
      expect(screen.getByPlaceholderText('Enter current password')).toBeInTheDocument();
    });

    it('hides the key-file option when the eligibility query fails', async () => {
      mockCanReplace.mockRejectedValueOnce(new Error('Journal must be unlocked'));
      renderForm();
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalled());
      await Promise.resolve();
      expect(keyFileRadio()).not.toBeInTheDocument();
    });

    it('does not query eligibility while the journal is locked', () => {
      authControls.setAuthState('locked');
      renderForm();
      expect(mockCanReplace).not.toHaveBeenCalled();
    });

    it('keeps the current-password flow as the default when eligible', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
      expect(screen.getByRole('radio', { name: 'Current password' })).toBeChecked();
      expect(screen.getByPlaceholderText('Enter current password')).toBeInTheDocument();
    });

    it('replaces the password with a selected key file and resets the form', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile('C:/keys/journal.key');
      expect(mockOpen).toHaveBeenCalledWith(
        expect.objectContaining({
          filters: [{ name: 'Key Files', extensions: ['key', 'txt'] }],
          multiple: false,
          directory: false,
        }),
      );
      expect(screen.queryByPlaceholderText('Enter current password')).not.toBeInTheDocument();

      fillNewPassword('fresh-pass');
      submit();
      await vi.waitFor(() => {
        expect(screen.getByText('Password changed successfully!')).toBeInTheDocument();
      });
      expect(mockReplacePassword).toHaveBeenCalledWith('C:/keys/journal.key', 'fresh-pass');
      expect(mockChangePassword).not.toHaveBeenCalled();
      expect(screen.getByRole('radio', { name: 'Current password' })).toBeChecked();
      expect((screen.getByPlaceholderText('Enter new password') as HTMLInputElement).value).toBe(
        '',
      );
    });

    it('requires a selected key file and matching passwords', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
      fireEvent.click(keyFileRadio()!);
      fillNewPassword('a');
      submit();
      await vi.waitFor(() =>
        expect(screen.getByText('Select a registered key file.')).toBeInTheDocument(),
      );

      mockOpen.mockResolvedValueOnce('C:/keys/journal.key');
      fireEvent.click(screen.getByRole('button', { name: 'Choose Key File' }));
      await vi.waitFor(() => expect(screen.getByText('journal.key')).toBeInTheDocument());
      fillNewPassword('a', 'b');
      submit();
      await vi.waitFor(() =>
        expect(screen.getByText('New passwords do not match')).toBeInTheDocument(),
      );
      expect(mockReplacePassword).not.toHaveBeenCalled();
    });

    it('keeps no path when the picker is cancelled', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
      fireEvent.click(keyFileRadio()!);
      mockOpen.mockResolvedValueOnce(null);
      fireEvent.click(screen.getByRole('button', { name: 'Choose Key File' }));
      await vi.waitFor(() => expect(mockOpen).toHaveBeenCalledOnce());
      await Promise.resolve();
      expect(screen.getByText('No file selected')).toBeInTheDocument();
    });

    it('drops a picker result that completes after the proof method changed', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
      fireEvent.click(keyFileRadio()!);
      const picker = deferred<string | null>();
      mockOpen.mockReturnValueOnce(picker.promise);
      fireEvent.click(screen.getByRole('button', { name: 'Choose Key File' }));

      fireEvent.click(screen.getByRole('radio', { name: 'Current password' }));
      fireEvent.click(keyFileRadio()!);
      picker.resolve('C:/keys/late.key');
      await picker.promise;
      await Promise.resolve();
      expect(screen.queryByText('late.key')).not.toBeInTheDocument();
      expect(screen.getByText('No file selected')).toBeInTheDocument();
    });

    it('drops a late eligibility response from an earlier journal', async () => {
      const first = deferred<boolean>();
      mockCanReplace.mockReturnValueOnce(first.promise).mockResolvedValueOnce(false);
      renderForm();
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledOnce());
      journalControls.setActiveJournalId('j2');
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledTimes(2));
      first.resolve(true);
      await first.promise;
      await Promise.resolve();
      expect(keyFileRadio()).not.toBeInTheDocument();
    });

    it('re-queries eligibility when the registered methods change', async () => {
      renderForm();
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledOnce());
      mockCanReplace.mockResolvedValueOnce(true);
      authControls.setAuthMethods([
        {
          id: 2,
          slot_type: 'keypair',
          label: 'Key',
          public_key_hex: 'aa',
          created_at: '',
          last_used: null,
        },
      ]);
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
    });

    it('ignores a submission result that arrives after a journal switch', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile();
      const pending = deferred<void>();
      mockReplacePassword.mockReturnValueOnce(pending.promise);
      fillNewPassword('fresh-pass');
      submit();
      journalControls.setActiveJournalId('j2');
      pending.reject(new Error('The journal changed before the password was replaced. Try again.'));
      await pending.promise.catch(() => undefined);
      await Promise.resolve();
      expect(
        screen.queryByText('The journal changed before the password was replaced. Try again.'),
      ).not.toBeInTheDocument();
      expect(screen.queryByText('Password changed successfully!')).not.toBeInTheDocument();
    });

    it('ignores a late success after the journal locked and reopened', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile();
      const pending = deferred<void>();
      mockReplacePassword.mockReturnValueOnce(pending.promise);
      fillNewPassword('fresh-pass');
      submit();
      authControls.setAuthState('locked');
      flush(); // The lock event settles before a later user unlock.
      authControls.setAuthState('unlocked');
      pending.resolve();
      await pending.promise;
      await Promise.resolve();
      expect(screen.queryByText('Password changed successfully!')).not.toBeInTheDocument();
      expect(screen.getByRole('button', { name: 'Change Password' })).not.toBeDisabled();
    });

    it('prevents a duplicate submission while one is in progress', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile();
      const pending = deferred<void>();
      mockReplacePassword.mockReturnValueOnce(pending.promise);
      fillNewPassword('fresh-pass');
      submit();
      submit();
      expect(screen.getByRole('button', { name: 'Change Password' })).toBeDisabled();
      pending.resolve();
      await vi.waitFor(() =>
        expect(screen.getByText('Password changed successfully!')).toBeInTheDocument(),
      );
      expect(mockReplacePassword).toHaveBeenCalledOnce();
    });

    it('disables the selected key-file flow during a refresh and drops it when the refresh fails', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile();
      fillNewPassword('fresh-pass');
      const refresh = deferred<boolean>();
      mockCanReplace.mockReturnValueOnce(refresh.promise);
      authControls.setAuthMethods([]);

      // While the refresh is pending, neither the picker nor submit may use the path.
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledTimes(2));
      expect(screen.getByRole('button', { name: 'Choose Key File' })).toBeDisabled();
      expect(screen.getByRole('button', { name: 'Change Password' })).toBeDisabled();
      submit();
      expect(mockReplacePassword).not.toHaveBeenCalled();

      refresh.reject(new Error('Journal state lock failed'));
      await refresh.promise.catch(() => undefined);
      await vi.waitFor(() =>
        expect(screen.getByPlaceholderText('Enter current password')).toBeInTheDocument(),
      );
      expect(screen.queryByText('journal.key')).not.toBeInTheDocument();
      expect(keyFileRadio()).not.toBeInTheDocument();
      fillField('Enter current password', 'oldpass');
      fillNewPassword('other-pass');
      submit();
      await vi.waitFor(() => expect(mockChangePassword).toHaveBeenCalledOnce());
      expect(mockReplacePassword).not.toHaveBeenCalled();
    });

    it('keeps the in-flight guard when the proof method changes during a submission', async () => {
      mockCanReplace.mockResolvedValue(true);
      renderForm();
      await chooseKeyFile();
      const pending = deferred<void>();
      mockReplacePassword.mockReturnValueOnce(pending.promise);
      fillNewPassword('fresh-pass');
      submit();

      // The radios are disabled; a change event that still reaches the form must not
      // re-enable submit.
      const passwordRadio = screen.getByRole('radio', { name: 'Current password' });
      expect(passwordRadio).toBeDisabled();
      fireEvent.change(passwordRadio);
      await vi.waitFor(() =>
        expect(screen.getByPlaceholderText('Enter current password')).toBeInTheDocument(),
      );
      expect(screen.getByRole('button', { name: 'Change Password' })).toBeDisabled();
      fillField('Enter current password', 'oldpass');
      fillNewPassword('second-pass');
      submit();
      expect(mockChangePassword).not.toHaveBeenCalled();

      pending.resolve();
      await pending.promise;
      await vi.waitFor(() =>
        expect(screen.getByRole('button', { name: 'Change Password' })).not.toBeDisabled(),
      );
      expect(mockReplacePassword).toHaveBeenCalledOnce();
      expect(mockChangePassword).not.toHaveBeenCalled();
    });

    it('drops a pending eligibility answer after the form unmounts', async () => {
      const answer = deferred<boolean>();
      mockCanReplace.mockReturnValueOnce(answer.promise);
      const { unmount } = renderForm();
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledOnce());
      unmount();
      answer.resolve(true);
      await answer.promise;
      await Promise.resolve();
      expect(keyFileRadio()).not.toBeInTheDocument();
    });

    it('shows a sanitized error when the key file is not accepted', async () => {
      mockCanReplace.mockResolvedValue(true);
      mockReplacePassword.mockRejectedValueOnce('Key file does not match any registered key');
      renderForm();
      await chooseKeyFile();
      fillNewPassword('fresh-pass');
      submit();
      await vi.waitFor(() =>
        expect(
          screen.getByText('This key file is not registered with this journal.'),
        ).toBeInTheDocument(),
      );
    });

    it('resets the selected key file and passwords when the policy toggle changes', async () => {
      mockCanReplace.mockResolvedValue(true);
      const [requireAll, setRequireAll] = createSignal(false);
      renderForm(requireAll);
      await chooseKeyFile();
      fillNewPassword('typed');
      setRequireAll(true);
      await vi.waitFor(() => expect(mockCanReplace).toHaveBeenCalledTimes(2));
      expect((screen.getByPlaceholderText('Enter new password') as HTMLInputElement).value).toBe(
        '',
      );
      expect(screen.queryByText('journal.key')).not.toBeInTheDocument();
    });

    it('resets the form when the modal closes', async () => {
      mockCanReplace.mockResolvedValue(true);
      const { setIsOpen } = renderForm();
      await chooseKeyFile();
      fillNewPassword('typed');
      setIsOpen(false);
      flush(); // Closing and reopening are separate user events.
      setIsOpen(true);
      await vi.waitFor(() => expect(keyFileRadio()).toBeInTheDocument());
      expect(screen.getByRole('radio', { name: 'Current password' })).toBeChecked();
      expect((screen.getByPlaceholderText('Enter new password') as HTMLInputElement).value).toBe(
        '',
      );
    });
  });
});
