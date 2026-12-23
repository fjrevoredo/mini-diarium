import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal, flush } from 'solid-js';
import { listen } from '@tauri-apps/api/event';
import { open as dialogOpen } from '@tauri-apps/plugin-dialog';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import type { BackupOverview, ExternalBackupState, ListedSnapshot } from '../../lib/tauri';

// The section is tested through the panel that owns it, because the panel supplies the
// blocking, the error line and the reload.
const [isFlatpak, setIsFlatpak] = createSignal(false);
const mocks = vi.hoisted(() => ({
  getBackupOverview: vi.fn(),
  listBackupsUnauthenticated: vi.fn(),
  getBackupPlaces: vi.fn(),
  setUserBackupsFolder: vi.fn(),
  refreshUserBackups: vi.fn(),
  createBackupNow: vi.fn(),
  deleteUserBackups: vi.fn(),
  setUserBackupsEnabled: vi.fn(),
}));
vi.mock('../../lib/tauri', () => mocks);
vi.mock('../../state/platform', () => ({
  isFlatpak: () => isFlatpak(),
  loadPlatformInfo: () => Promise.resolve(),
}));
vi.mock('../../state/journals', () => ({
  journals: () => [{ id: 'j1', auto_protected: false }],
  activeJournalId: () => 'j1',
}));
vi.mock('../../state/auth', () => ({ sessionLost: vi.fn() }));
vi.mock('../../state/entries', () => ({ executeCleanupCallbacks: vi.fn() }));
vi.mock('../../state/session', () => ({ refreshAfterRestore: vi.fn() }));
vi.mock('./BackupInspectDialog', () => ({ default: () => null }));

import BackupsPanel from './BackupsPanel';

const DAMAGED_LIST = 'The list of backups in this folder is damaged';

const DEFAULT_PLACES = {
  selected: null,
  user: 'D:\\Journal\\backups',
  safety: null,
  waiting: null,
};
const EXTERNAL_PLACES = {
  selected: 'E:\\Backups',
  user: 'E:\\Backups\\fenmark-j1',
  safety: 'C:\\App\\safety\\j1',
  waiting: { path: 'C:\\App\\user-backups\\j1\\outbox', count: 1 },
};

const row = (overrides: Partial<ListedSnapshot> = {}): ListedSnapshot => ({
  file_name: 'backup-2026-08-06-09h30m00.db',
  created_at: '2026-08-06T09:30:00Z',
  trigger: 'manual',
  byte_size: 4096,
  sqlite_change_counter: 21,
  db_schema_version: 16,
  app_version: '0.9.0',
  entry_count: 3,
  entry_date_range: null,
  auth_slot_types: ['password'],
  verified: true,
  pending: false,
  damaged: false,
  ...overrides,
});

const external = (overrides: Partial<ExternalBackupState> = {}): ExternalBackupState => ({
  status: 'published',
  last_copy_at: '2026-08-06T09:31:00Z',
  pending: 0,
  copying: false,
  ...overrides,
});

const overview = (
  state: ExternalBackupState | null,
  snapshots: ListedSnapshot[] = [],
): BackupOverview => {
  const health = {
    snapshot_count: snapshots.length,
    verified_count: snapshots.length,
    total_bytes: 0,
    budget_bytes: 2147483648,
    budget_exceeded: false,
    newest_created_at: snapshots[0]?.created_at ?? null,
    oldest_created_at: null,
    last_failure: null,
    directory_accessible: state?.status !== 'unavailable',
    recent: 10,
    daily_days: 14,
    weekly_weeks: 8,
    monthly_months: 12,
  };
  return {
    journal_key: 'j1',
    journal_id: 'j1',
    enabled: true,
    user: { error: false, snapshots, health, external: state },
    safety: { error: false, snapshots: [], health, external: null },
  };
};

const changed = (overrides = {}) => ({
  changed: true,
  warnings: [],
  moved: 0,
  left: 0,
  old_unavailable: false,
  ...overrides,
});

const show = (reduced = false) =>
  renderWithI18n(() => <BackupsPanel isVisible={() => true} reduced={reduced} />);

const choose = async (path: string | null) => {
  vi.mocked(dialogOpen).mockResolvedValueOnce(path);
  const button = await screen.findByTestId('backup-folder-change');
  await waitFor(() => expect(button).toBeEnabled());
  fireEvent.click(button);
  await waitFor(() => expect(dialogOpen).toHaveBeenCalled());
};

describe('BackupFolderSection', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setIsFlatpak(false);
    flush();
    mocks.getBackupOverview.mockResolvedValue(overview(null));
    mocks.getBackupPlaces.mockResolvedValue(DEFAULT_PLACES);
    mocks.setUserBackupsFolder.mockReset().mockResolvedValue(changed());
    mocks.refreshUserBackups.mockResolvedValue(undefined);
  });

  it('changes the folder without a question when there are no backups', async () => {
    show();
    expect(await screen.findByTestId('backup-folder-path')).toHaveTextContent(/default folder/i);
    expect(screen.queryByTestId('backup-folder-default')).not.toBeInTheDocument();

    mocks.getBackupOverview.mockResolvedValue(overview(external()));
    mocks.getBackupPlaces.mockResolvedValue(EXTERNAL_PLACES);
    await choose('E:\\Backups');

    await waitFor(() =>
      expect(mocks.setUserBackupsFolder).toHaveBeenCalledWith('j1', 'E:\\Backups', false, false),
    );
    await waitFor(() =>
      expect(screen.getByTestId('backup-folder-path')).toHaveTextContent('E:\\Backups'),
    );
    expect(screen.getByTestId('backup-folder-notices')).toHaveTextContent(/folder was changed/i);
    await waitFor(() => expect(screen.getByTestId('backup-folder-default')).toBeEnabled());
    expect(screen.queryByText(/on this device only/)).not.toBeInTheDocument();
  });

  it('changes nothing when the folder dialog is cancelled', async () => {
    show();
    await choose(null);
    await Promise.resolve();
    expect(mocks.setUserBackupsFolder).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it.each([
    ['backup-folder-move', true],
    ['backup-folder-leave', false],
  ])('asks about existing backups and sends the choice of %s', async (button, move) => {
    mocks.getBackupOverview.mockResolvedValue(overview(null, [row()]));
    mocks.setUserBackupsFolder.mockResolvedValue(changed(move ? { moved: 1 } : { left: 1 }));
    show();
    await choose('E:\\Backups');

    const moveButton = await screen.findByTestId('backup-folder-move');
    await waitFor(() => expect(moveButton).toHaveFocus());
    expect(mocks.setUserBackupsFolder).not.toHaveBeenCalled();
    expect(within(screen.getByRole('dialog')).getByTestId('backup-place')).toHaveTextContent(
      DEFAULT_PLACES.user,
    );
    fireEvent.click(screen.getByTestId(button));

    await waitFor(() =>
      expect(mocks.setUserBackupsFolder).toHaveBeenCalledWith('j1', 'E:\\Backups', move, false),
    );
    expect(await screen.findByTestId('backup-folder-notices')).toHaveTextContent(
      move
        ? 'Backups moved: 1.'
        : `Backups that stayed in the previous folder: 1.Location: ${DEFAULT_PLACES.user}`,
    );
  });

  it('changes nothing when the move question is closed with Escape', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(null, [row()]));
    show();
    await choose('E:\\Backups');
    await screen.findByTestId('backup-folder-move');
    fireEvent.keyDown(document, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(mocks.setUserBackupsFolder).not.toHaveBeenCalled();
  });

  it('repairs the current folder without the move question', async () => {
    mocks.getBackupOverview.mockResolvedValue(
      overview(external({ status: 'not_our_store' }), [row()]),
    );
    mocks.getBackupPlaces.mockResolvedValue(EXTERNAL_PLACES);
    mocks.setUserBackupsFolder.mockResolvedValue(
      changed({ changed: false, warnings: ['app_data'] }),
    );
    show();
    await screen.findByText('E:\\Backups\\fenmark-j1');
    await choose('E:\\Backups');
    await waitFor(() =>
      expect(mocks.setUserBackupsFolder).toHaveBeenCalledWith('j1', 'E:\\Backups', false, false),
    );
    const notices = await screen.findByTestId('backup-folder-notices');
    expect(notices).toHaveTextContent(/AppData folder/i);
    expect(notices).not.toHaveTextContent(/folder was changed/i);
  });

  it('returns to the default folder', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(external(), [row()]));
    mocks.getBackupPlaces.mockResolvedValue(EXTERNAL_PLACES);
    show();
    fireEvent.click(await screen.findByTestId('backup-folder-default'));
    fireEvent.click(await screen.findByTestId('backup-folder-move'));
    await waitFor(() =>
      expect(mocks.setUserBackupsFolder).toHaveBeenCalledWith('j1', null, true, false),
    );
  });

  it('shows every warning and the state of the previous folder', async () => {
    mocks.setUserBackupsFolder.mockResolvedValue(
      changed({ warnings: ['local_only', 'app_data'], old_unavailable: true }),
    );
    show();
    await choose('E:\\Backups');
    const notices = await screen.findByTestId('backup-folder-notices');
    expect(notices).toHaveTextContent(/has no password/i);
    expect(notices).toHaveTextContent(/inside the Windows AppData folder/i);
    expect(notices).toHaveTextContent(/previous folder was not available/i);
    expect(notices).toHaveTextContent(DEFAULT_PLACES.user);
  });

  it('shows a sanitized error when the folder is refused', async () => {
    mocks.setUserBackupsFolder.mockRejectedValue('This folder already holds data of the app');
    show();
    await choose('E:\\Backups');
    expect(await screen.findByRole('alert')).toHaveTextContent(/select another folder/i);
    expect(screen.getByTestId('backup-folder-change')).toBeEnabled();
    expect(screen.queryByTestId('backup-folder-notices')).not.toBeInTheDocument();
  });

  it('offers a new list for a damaged one, and keeps the move choice', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(null, [row()]));
    mocks.setUserBackupsFolder.mockRejectedValueOnce(DAMAGED_LIST);
    show();
    await choose('E:\\Backups');
    fireEvent.click(await screen.findByTestId('backup-folder-move'));
    fireEvent.click(await screen.findByTestId('backup-folder-rebuild'));
    await waitFor(() =>
      expect(mocks.setUserBackupsFolder).toHaveBeenLastCalledWith('j1', 'E:\\Backups', true, true),
    );
    expect(await screen.findByTestId('backup-folder-notices')).toBeInTheDocument();
  });

  it('shows the waiting state offline, and tries again on request', async () => {
    mocks.getBackupOverview.mockResolvedValue(
      overview(external({ status: 'unavailable', pending: 1 }), [row({ pending: true })]),
    );
    mocks.getBackupPlaces.mockResolvedValue(EXTERNAL_PLACES);
    show();
    const waiting = await screen.findByTestId('backup-folder-waiting');
    await waitFor(() => expect(waiting).toHaveTextContent(EXTERNAL_PLACES.waiting.path));
    expect(screen.getByTestId('backups-section-safety')).toHaveTextContent(EXTERNAL_PLACES.safety);
    expect(waiting).toHaveTextContent('Waiting for the folder');
    expect(waiting).toHaveTextContent('Backups that wait on this device: 1.');
    expect(screen.getByTestId('backup-folder-last-copy')).toHaveTextContent(/2026/);
    const section = screen.getByTestId('backups-section-user');
    expect(within(section).getByTestId('backups-health-problem')).toHaveTextContent(
      /stay on this device until the folder is back/i,
    );
    expect(screen.getByTestId('backups-item-pending')).toBeInTheDocument();

    mocks.getBackupOverview.mockResolvedValue(overview(external(), [row()]));
    fireEvent.click(screen.getByTestId('backup-folder-retry'));
    await waitFor(() => expect(mocks.refreshUserBackups).toHaveBeenCalled());
    await waitFor(() =>
      expect(screen.queryByTestId('backup-folder-waiting')).not.toBeInTheDocument(),
    );
    expect(screen.queryByTestId('backups-item-pending')).not.toBeInTheDocument();
  });

  it('loads again when the backend reports a change of this journal only', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(external({ pending: 1, copying: true })));
    show();
    expect(await screen.findByTestId('backup-folder-waiting')).toHaveTextContent(/copying/i);
    const handler = vi.mocked(listen).mock.calls.find(([name]) => name === 'backups-changed')![1];

    mocks.getBackupOverview.mockResolvedValue(overview(external()));
    handler({ event: 'backups-changed', id: 1, payload: 'j2' });
    expect(mocks.getBackupOverview).toHaveBeenCalledTimes(1);
    handler({ event: 'backups-changed', id: 2, payload: 'j1' });
    await waitFor(() =>
      expect(screen.queryByTestId('backup-folder-waiting')).not.toBeInTheDocument(),
    );
  });

  it('marks a damaged backup', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(external(), [row({ damaged: true })]));
    show();
    expect(await screen.findByTestId('backups-item-damaged')).toHaveTextContent(/damaged/i);
  });

  it('says that a new backup waits for the folder', async () => {
    mocks.getBackupOverview.mockResolvedValue(overview(external({ status: 'unavailable' })));
    mocks.createBackupNow.mockResolvedValue({ snapshot: row(), pending: true });
    show();
    const create = await screen.findByTestId('backups-create-button');
    await waitFor(() => expect(create).toBeEnabled());
    fireEvent.click(create);
    expect(await screen.findByText(/will be copied when the folder is available/i)).toBeVisible();
  });

  it('says that backups in a folder that is away were not deleted', async () => {
    let enabled = true;
    mocks.getBackupOverview.mockImplementation(async () => ({
      ...overview(external({ status: 'unavailable' }), [row()]),
      enabled,
    }));
    mocks.setUserBackupsEnabled.mockImplementation(async () => {
      enabled = false;
    });
    mocks.deleteUserBackups.mockResolvedValue({ deleted: 0, failed: 1, folder_unavailable: true });
    show();
    fireEvent.click(await screen.findByTestId('backups-auto-toggle'));
    fireEvent.click(await screen.findByText('Delete all listed user backups'));
    expect(await screen.findByRole('alert')).toHaveTextContent(/folder is not available/i);
  });

  it('shows the state but no path and no change controls on the lock screen', async () => {
    mocks.listBackupsUnauthenticated.mockResolvedValue(
      overview(external({ status: 'unavailable', pending: 1 })),
    );
    show(true);
    const section = await screen.findByTestId('backup-folder-section');
    expect(section).toHaveTextContent(/a folder that you selected/i);
    expect(screen.queryByTestId('backup-folder-path')).not.toBeInTheDocument();
    expect(screen.queryByTestId('backup-folder-change')).not.toBeInTheDocument();
    expect(screen.queryByTestId('backup-folder-default')).not.toBeInTheDocument();
    expect(mocks.getBackupPlaces).not.toHaveBeenCalled();
    expect(screen.queryByTestId('backup-place')).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId('backup-folder-retry'));
    await waitFor(() => expect(mocks.refreshUserBackups).toHaveBeenCalled());
  });

  it('shows no folder part on the lock screen for the default folder', async () => {
    mocks.listBackupsUnauthenticated.mockResolvedValue(overview(null));
    show(true);
    await screen.findAllByTestId('backups-empty');
    expect(screen.queryByTestId('backup-folder-section')).not.toBeInTheDocument();
  });

  it('explains the refused temporary folders on Flatpak only', async () => {
    show();
    await screen.findByTestId('backup-folder-path');
    expect(screen.queryByTestId('backup-folder-flatpak')).not.toBeInTheDocument();
    setIsFlatpak(true);
    flush();
    expect(screen.getByTestId('backup-folder-flatpak')).toHaveTextContent(/permanent access/i);
  });
});
