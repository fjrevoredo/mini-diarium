import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { createSignal, flush } from 'solid-js';
import { save as dialogSave, open as dialogOpen } from '@tauri-apps/plugin-dialog';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';

const [isFlatpak, setIsFlatpak] = createSignal(false);
const mocks = vi.hoisted(() => ({
  prepareJournalRecovery: vi.fn(),
  cancelJournalRecovery: vi.fn(),
  getDefaultJournalDir: vi.fn(),
  recoverJournal: vi.fn(),
  refreshAuthState: vi.fn(),
  loadPlatformInfo: vi.fn(),
}));
vi.mock('../../lib/tauri', () => ({
  prepareJournalRecovery: mocks.prepareJournalRecovery,
  cancelJournalRecovery: mocks.cancelJournalRecovery,
  getDefaultJournalDir: mocks.getDefaultJournalDir,
}));
vi.mock('../../state/platform', () => ({
  isFlatpak: () => isFlatpak(),
  loadPlatformInfo: mocks.loadPlatformInfo,
}));
vi.mock('../../state/journals', () => ({
  journals: () => [],
  activeJournalId: () => null,
  recoverJournal: mocks.recoverJournal,
}));
vi.mock('../../state/auth', () => ({
  error: () => null,
  refreshAuthState: mocks.refreshAuthState,
  resetAuthTransientState: () => undefined,
}));

import JournalPicker from './JournalPicker';

const offer = {
  token: 'tok',
  created_at: '2026-08-06T09:30:00Z',
  sign_in_types: ['password', 'keypair'],
  require_all_auth: false,
};

/** Starts the recovery in the journal picker with a selected backup file. */
const start = async () => {
  const view = renderWithI18n(() => <JournalPicker />);
  vi.mocked(dialogOpen).mockResolvedValueOnce('E:\\Backups\\b.db');
  fireEvent.click(screen.getByTestId('recover-journal-button'));
  await screen.findByTestId('recover-journal-form');
  return view;
};

const fill = async (path = 'C:\\Journals\\old.db') => {
  fireEvent.input(await screen.findByTestId('recover-journal-name'), {
    target: { value: 'Old' },
  });
  vi.mocked(dialogSave).mockResolvedValueOnce(path);
  fireEvent.click(screen.getByTestId('recover-journal-location'));
  await screen.findByText(path);
  expect(screen.getByTestId('recover-journal-submit')).toBeEnabled();
};

describe('RecoverJournalForm', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setIsFlatpak(false);
    flush();
    mocks.prepareJournalRecovery.mockResolvedValue(offer);
    mocks.cancelJournalRecovery.mockResolvedValue(undefined);
    mocks.getDefaultJournalDir.mockResolvedValue('C:\\Docs');
    mocks.recoverJournal.mockResolvedValue(undefined);
    mocks.refreshAuthState.mockResolvedValue(undefined);
    mocks.loadPlatformInfo.mockResolvedValue(undefined);
  });

  it('shows the backup, saves the new journal and goes to the unlock screen', async () => {
    await start();
    const info = await screen.findByTestId('recover-journal-info');
    expect(mocks.prepareJournalRecovery).toHaveBeenCalledWith('E:\\Backups\\b.db');
    expect(info).toHaveTextContent(/2026/);
    expect(info).toHaveTextContent('Opens with: Password, Key File');
    expect(info).toHaveTextContent(/had on that date/i);

    await fill();
    expect(dialogSave).toHaveBeenCalledWith(
      expect.objectContaining({ defaultPath: 'C:\\Docs\\recovered-journal.db' }),
    );
    fireEvent.click(screen.getByTestId('recover-journal-submit'));

    await waitFor(() =>
      expect(mocks.recoverJournal).toHaveBeenCalledWith('tok', 'Old', 'C:\\Journals', 'old.db'),
    );
    await waitFor(() => expect(mocks.refreshAuthState).toHaveBeenCalled());
    await waitFor(() =>
      expect(screen.queryByTestId('recover-journal-form')).not.toBeInTheDocument(),
    );
    expect(mocks.cancelJournalRecovery).not.toHaveBeenCalled();
  });

  it('starts nothing when no file is selected', async () => {
    renderWithI18n(() => <JournalPicker />);
    vi.mocked(dialogOpen).mockResolvedValueOnce(null);
    fireEvent.click(screen.getByTestId('recover-journal-button'));
    await waitFor(() => expect(dialogOpen).toHaveBeenCalled());
    expect(screen.queryByTestId('recover-journal-form')).not.toBeInTheDocument();
    expect(mocks.prepareJournalRecovery).not.toHaveBeenCalled();
  });

  it('deletes the prepared copy on cancel', async () => {
    await start();
    await screen.findByTestId('recover-journal-info');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(mocks.cancelJournalRecovery).toHaveBeenCalledWith('tok'));
    expect(screen.getByTestId('recover-journal-button')).toBeInTheDocument();
    expect(mocks.recoverJournal).not.toHaveBeenCalled();
  });

  it('deletes a copy that becomes ready after the form is closed', async () => {
    let ready!: (value: typeof offer) => void;
    mocks.prepareJournalRecovery.mockReturnValue(new Promise((resolve) => (ready = resolve)));
    await start();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() =>
      expect(screen.queryByTestId('recover-journal-form')).not.toBeInTheDocument(),
    );
    ready(offer);
    await waitFor(() => expect(mocks.cancelJournalRecovery).toHaveBeenCalledWith('tok'));
  });

  it.each([
    ['This backup file is damaged', /backup file is damaged/i],
    [
      'This backup opens only on the device that made it, and this device has no key for it',
      /only with the Fenmark installation that made it/i,
    ],
  ])('explains "%s" and lets the user select another file', async (raw, message) => {
    mocks.prepareJournalRecovery.mockRejectedValueOnce(raw);
    await start();
    expect(await screen.findByRole('alert')).toHaveTextContent(message);
    expect(screen.queryByTestId('recover-journal-submit')).not.toBeInTheDocument();

    vi.mocked(dialogOpen).mockResolvedValueOnce('E:\\Backups\\c.db');
    fireEvent.click(screen.getByRole('button', { name: /browse/i }));
    await screen.findByTestId('recover-journal-info');
    expect(mocks.prepareJournalRecovery).toHaveBeenLastCalledWith('E:\\Backups\\c.db');
  });

  it('keeps the recovery open when the target exists', async () => {
    mocks.recoverJournal.mockRejectedValueOnce(
      'A file with this name already exists in the folder',
    );
    await start();
    await fill();
    fireEvent.click(screen.getByTestId('recover-journal-submit'));
    expect(await screen.findByRole('alert')).toHaveTextContent(/already exists/i);

    await fill('C:\\Journals\\other.db');
    fireEvent.click(screen.getByTestId('recover-journal-submit'));
    await waitFor(() =>
      expect(mocks.recoverJournal).toHaveBeenLastCalledWith(
        'tok',
        'Old',
        'C:\\Journals',
        'other.db',
      ),
    );
  });

  it('asks for a name', async () => {
    await start();
    await fill();
    fireEvent.input(screen.getByTestId('recover-journal-name'), { target: { value: '  ' } });
    fireEvent.click(screen.getByTestId('recover-journal-submit'));
    expect(await screen.findByRole('alert')).toHaveTextContent(/name is required/i);
    expect(mocks.recoverJournal).not.toHaveBeenCalled();
  });

  it('uses the default folder and a filename field on Flatpak', async () => {
    setIsFlatpak(true);
    flush();
    mocks.getDefaultJournalDir.mockResolvedValue('/home/u/Documents');
    await start();
    fireEvent.input(await screen.findByTestId('recover-journal-name'), {
      target: { value: 'Old' },
    });
    expect(screen.queryByTestId('recover-journal-location')).not.toBeInTheDocument();
    fireEvent.input(screen.getByLabelText('Filename'), { target: { value: 'old.db' } });
    await waitFor(() => expect(screen.getByTestId('recover-journal-submit')).toBeEnabled());
    fireEvent.click(screen.getByTestId('recover-journal-submit'));
    await waitFor(() =>
      expect(mocks.recoverJournal).toHaveBeenCalledWith(
        'tok',
        'Old',
        '/home/u/Documents',
        'old.db',
      ),
    );
    expect(dialogSave).not.toHaveBeenCalled();
  });
});
