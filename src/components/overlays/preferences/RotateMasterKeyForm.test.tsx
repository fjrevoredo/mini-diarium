import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen } from '@solidjs/testing-library';
import { fireEvent } from '../../../test/fire-event';
import { createSignal, flush } from 'solid-js';
import { renderWithI18n } from '../../../test/i18n-test-utils';
import { RotateMasterKeyForm } from './RotateMasterKeyForm';
import * as authStateModule from '../../../state/auth';

const { mockRotate, mockOpen, mockConfirm } = vi.hoisted(() => ({
  mockRotate: vi.fn((_password: string | null, _keyPath: string | null) =>
    Promise.resolve({ generation: 1, slots: 1 }),
  ),
  mockOpen: vi.fn((_options?: unknown) => Promise.resolve(null as string | null)),
  mockConfirm: vi.fn((_msg: string, _options?: unknown) => Promise.resolve(true)),
}));

vi.mock('../../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri');
  return { ...actual, rotateMasterKey: mockRotate };
});
vi.mock('../../../lib/dialog', () => ({ open: mockOpen }));
vi.mock('../../../state/confirm-dialog', () => ({ confirmInApp: mockConfirm }));
vi.mock('../../../state/auth', async () => {
  const { createSignal } = await import('solid-js');
  const [authState, setAuthState] = createSignal<string>('unlocked');
  const [authMethods, setAuthMethods] = createSignal<unknown[]>([]);
  return { authState, setAuthState, authMethods, setAuthMethods };
});

type Settable<T> = { [K in keyof T]: T[K] } & Record<string, (v: unknown) => void>;
const authControls = authStateModule as unknown as Settable<typeof authStateModule>;

const method = (slot_type: string) => ({
  id: 1,
  slot_type,
  label: slot_type,
  public_key_hex: null,
  created_at: '2026-01-01T00:00:00Z',
  last_used: null,
});

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function renderForm() {
  const [isOpen, setIsOpen] = createSignal(true);
  const result = renderWithI18n(() => <RotateMasterKeyForm isOpen={isOpen} />);
  return { ...result, setIsOpen };
}

const rotateButton = () => screen.getByRole('button', { name: 'Replace Encryption Key' });
const passwordInput = () => screen.getByPlaceholderText('Enter your password');

describe('RotateMasterKeyForm', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockRotate.mockResolvedValue({ generation: 1, slots: 1 });
    mockConfirm.mockResolvedValue(true);
    mockOpen.mockResolvedValue(null);
    authControls.setAuthState('unlocked');
    authControls.setAuthMethods([method('password')]);
  });

  it('asks for the password when the journal has one', async () => {
    renderForm();
    fireEvent.click(rotateButton());
    await vi.waitFor(() =>
      expect(screen.getByText('Enter your password to continue.')).toBeInTheDocument(),
    );
    expect(mockConfirm).not.toHaveBeenCalled();
    expect(mockRotate).not.toHaveBeenCalled();
  });

  it('confirms, rotates with the password, and keeps the result note on screen', async () => {
    renderForm();
    fireEvent.input(passwordInput(), { target: { value: 'pw' } });
    fireEvent.click(rotateButton());

    await vi.waitFor(() => expect(screen.getByTestId('rotate-key-success')).toBeInTheDocument());
    expect(mockConfirm).toHaveBeenCalledTimes(1);
    expect(mockRotate).toHaveBeenCalledWith('pw', null);
    expect((passwordInput() as HTMLInputElement).value).toBe('');
  });

  it('does nothing when the user cancels the confirmation', async () => {
    mockConfirm.mockResolvedValue(false);
    renderForm();
    fireEvent.input(passwordInput(), { target: { value: 'pw' } });
    fireEvent.click(rotateButton());
    await vi.waitFor(() => expect(mockConfirm).toHaveBeenCalled());
    expect(mockRotate).not.toHaveBeenCalled();
    expect(screen.queryByTestId('rotate-key-success')).not.toBeInTheDocument();
  });

  it('shows a mapped error and no success note when the rotation fails', async () => {
    mockRotate.mockRejectedValue('Incorrect password');
    renderForm();
    fireEvent.input(passwordInput(), { target: { value: 'nope' } });
    fireEvent.click(rotateButton());
    await vi.waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    expect(screen.getByRole('alert').textContent).toBe('Incorrect password.');
    expect(screen.queryByTestId('rotate-key-success')).not.toBeInTheDocument();
  });

  it('disables the button while the rotation runs and refuses a second request', async () => {
    const pending = deferred<{ generation: number; slots: number }>();
    mockRotate.mockReturnValue(pending.promise);
    renderForm();
    fireEvent.input(passwordInput(), { target: { value: 'pw' } });
    fireEvent.click(rotateButton());
    await vi.waitFor(() =>
      expect(screen.getByRole('button', { name: 'Replacing key…' })).toBeDisabled(),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Replacing key…' }));
    expect(mockRotate).toHaveBeenCalledTimes(1);
    pending.resolve({ generation: 1, slots: 1 });
    await vi.waitFor(() => expect(rotateButton()).not.toBeDisabled());
  });

  it('uses a registered key file when the journal has no password', async () => {
    authControls.setAuthMethods([method('keypair')]);
    renderForm();
    expect(screen.queryByPlaceholderText('Enter your password')).not.toBeInTheDocument();

    fireEvent.click(rotateButton());
    await vi.waitFor(() =>
      expect(screen.getByText('Select a registered key file.')).toBeInTheDocument(),
    );
    expect(mockRotate).not.toHaveBeenCalled();

    mockOpen.mockResolvedValueOnce('C:/keys/journal.key');
    fireEvent.click(screen.getByRole('button', { name: 'Choose Key File' }));
    await vi.waitFor(() => expect(screen.getByText('journal.key')).toBeInTheDocument());
    fireEvent.click(rotateButton());
    await vi.waitFor(() => expect(mockRotate).toHaveBeenCalledWith(null, 'C:/keys/journal.key'));
  });

  it('needs no credential for a local-only journal', async () => {
    authControls.setAuthMethods([method('auto')]);
    renderForm();
    expect(screen.queryByPlaceholderText('Enter your password')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Choose Key File' })).not.toBeInTheDocument();
    fireEvent.click(rotateButton());
    await vi.waitFor(() => expect(mockRotate).toHaveBeenCalledWith(null, null));
  });

  it('drops a late result after the form closes', async () => {
    const pending = deferred<{ generation: number; slots: number }>();
    mockRotate.mockReturnValue(pending.promise);
    const { setIsOpen } = renderForm();
    fireEvent.input(passwordInput(), { target: { value: 'pw' } });
    fireEvent.click(rotateButton());
    await vi.waitFor(() => expect(mockRotate).toHaveBeenCalled());
    setIsOpen(false);
    flush(); // Closing and reopening are separate user events.
    setIsOpen(true);
    pending.resolve({ generation: 1, slots: 1 });
    await Promise.resolve();
    await Promise.resolve();
    expect(screen.queryByTestId('rotate-key-success')).not.toBeInTheDocument();
  });
});
