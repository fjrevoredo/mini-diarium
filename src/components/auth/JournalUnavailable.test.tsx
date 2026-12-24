import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, fireEvent } from '@solidjs/testing-library';
import { flush } from 'solid-js';
import { renderWithI18n } from '../../test/i18n-test-utils';

const mocks = vi.hoisted(() => ({
  removeJournal: vi.fn(),
  getBackupPlaces: vi.fn(),
  getJournalPath: vi.fn(),
  createJournalHere: vi.fn(),
  goToJournalPicker: vi.fn(),
  autoProtected: vi.fn(() => false),
}));

vi.mock('../../state/journals', () => ({
  journals: () => [
    { id: 'j1', name: 'Travel', path: '/drive', auto_protected: mocks.autoProtected() },
  ],
  activeJournalId: () => 'j1',
  removeJournal: mocks.removeJournal,
}));
vi.mock('../../state/auth', () => ({
  createJournalHere: mocks.createJournalHere,
  goToJournalPicker: mocks.goToJournalPicker,
}));
vi.mock('../../lib/tauri', () => ({
  getBackupPlaces: mocks.getBackupPlaces,
  getJournalPath: mocks.getJournalPath,
}));

import JournalUnavailable from './JournalUnavailable';

const places = { selected: null, user: null, safety: '/app/safety/j1', waiting: null };

describe('JournalUnavailable', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.getJournalPath.mockResolvedValue('/drive/diary.db');
    mocks.getBackupPlaces.mockResolvedValue(places);
    mocks.removeJournal.mockResolvedValue(false);
    mocks.autoProtected.mockReturnValue(false);
  });

  const askToRemove = async () => {
    fireEvent.click(screen.getByRole('button', { name: 'Remove from list' }));
    await screen.findByRole('dialog');
  };
  const confirmRemoval = () => fireEvent.click(screen.getByRole('button', { name: 'Remove' }));

  it('names the journal and its file, and offers a new journal when the file is missing', async () => {
    renderWithI18n(() => <JournalUnavailable missing />);

    expect(screen.getByTestId('journal-unavailable-screen')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Journal file not found' })).toBeInTheDocument();
    expect(screen.getByText('Travel')).toBeInTheDocument();
    expect(await screen.findByText('/drive/diary.db')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('journal-missing-create-button'));
    expect(mocks.createJournalHere).toHaveBeenCalledOnce();
  });

  it('offers no new journal when the location is not reachable', () => {
    renderWithI18n(() => <JournalUnavailable missing={false} />);

    expect(
      screen.getByRole('heading', { name: 'Journal location not reachable' }),
    ).toBeInTheDocument();
    expect(screen.queryByTestId('journal-missing-create-button')).toBeNull();
  });

  it('protects the only key of a local-only journal', () => {
    mocks.autoProtected.mockReturnValue(true);
    renderWithI18n(() => <JournalUnavailable missing />);

    expect(screen.getByText(/Do not remove it from the list/)).toBeInTheDocument();
    expect(screen.queryByText(/remove the journal from the list/)).toBeNull();
    expect(screen.queryByTestId('journal-missing-create-button')).toBeNull();
  });

  it('works without the path of the journal', async () => {
    mocks.getJournalPath.mockRejectedValue('State lock poisoned');
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    await vi.waitFor(() => expect(mocks.getJournalPath).toHaveBeenCalled());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('button', { name: /back to journals/i })).toBeEnabled();
  });

  it('goes back to the journal list', () => {
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    fireEvent.click(screen.getByRole('button', { name: /back to journals/i }));
    expect(mocks.goToJournalPicker).toHaveBeenCalledExactlyOnceWith();
  });

  it('removes the journal only after the confirmation, then shows the list', async () => {
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    await askToRemove();
    expect(mocks.removeJournal).not.toHaveBeenCalled();
    confirmRemoval();
    await vi.waitFor(() => expect(mocks.removeJournal).toHaveBeenCalledWith('j1', false, 0));
    await vi.waitFor(() => expect(mocks.goToJournalPicker).toHaveBeenCalledOnce());
  });

  it('asks for consent when backups of the journal exist only on this device', async () => {
    mocks.getBackupPlaces.mockResolvedValue({ ...places, waiting: { path: '/app/w', count: 2 } });
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    await askToRemove();
    expect(screen.getByRole('button', { name: 'Remove' })).toBeDisabled();
  });

  it('asks for consent before it deletes the key of a local-only journal', async () => {
    mocks.autoProtected.mockReturnValue(true);
    renderWithI18n(() => <JournalUnavailable missing />);
    await askToRemove();
    expect(screen.getByRole('button', { name: 'Remove' })).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /delete the key/i }));
    flush();
    confirmRemoval();
    await vi.waitFor(() => expect(mocks.removeJournal).toHaveBeenCalledWith('j1', false, 0));
  });

  it('gives the list a notice when some backups could not be deleted', async () => {
    mocks.removeJournal.mockResolvedValue(true);
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    await askToRemove();
    confirmRemoval();
    await vi.waitFor(() =>
      expect(mocks.goToJournalPicker).toHaveBeenCalledWith(expect.stringMatching(/backup/i)),
    );
  });

  it('stays on the screen with a clean message when the removal fails', async () => {
    mocks.removeJournal.mockRejectedValue('Failed to write /secret/config.json: os error 5');
    renderWithI18n(() => <JournalUnavailable missing={false} />);
    await askToRemove();
    confirmRemoval();
    const alert = await screen.findByRole('alert');
    flush();
    expect(alert.textContent).not.toMatch(/secret|os error/);
    expect(mocks.goToJournalPicker).not.toHaveBeenCalled();
  });
});
