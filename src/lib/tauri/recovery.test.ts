import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { cancelJournalRecovery, finishJournalRecovery, prepareJournalRecovery } from './recovery';
import { getBackupPlaces, refreshUserBackups, setUserBackupsFolder } from './backup';

const mockInvoke = vi.mocked(invoke);

describe('recovery and backup folder wrappers', () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue(null);
  });

  it.each([
    [() => prepareJournalRecovery('/b.db'), 'prepare_journal_recovery', { path: '/b.db' }],
    [
      () => finishJournalRecovery('t', 'n', '/d', 'f.db'),
      'finish_journal_recovery',
      { token: 't', name: 'n', folder: '/d', filename: 'f.db' },
    ],
    [() => cancelJournalRecovery('t'), 'cancel_journal_recovery', { token: 't' }],
    [() => getBackupPlaces('j1'), 'get_backup_places', { journalId: 'j1' }],
    [
      () => setUserBackupsFolder('j1', null, true, false),
      'set_user_backups_folder',
      { journalId: 'j1', folder: null, moveExisting: true, rebuild: false },
    ],
  ])('call %#: sends the arguments that the backend expects', async (call, command, args) => {
    await call();
    expect(mockInvoke).toHaveBeenCalledWith(command, args);
  });

  it('refreshUserBackups → refresh_user_backups', async () => {
    await refreshUserBackups();
    expect(mockInvoke).toHaveBeenCalledWith('refresh_user_backups');
  });
});
