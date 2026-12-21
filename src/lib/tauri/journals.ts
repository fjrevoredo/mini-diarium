import { invoke } from '@tauri-apps/api/core';

// Journal commands
export interface JournalConfig {
  user_backups_enabled?: boolean;
  id: string;
  name: string;
  path: string;
  auto_protected: boolean; // true if journal uses local key (no password)
  require_all_auth: boolean;
  db_filename: string; // e.g. "diary.db"; always populated
}

export async function listJournals(): Promise<JournalConfig[]> {
  return await invoke('list_journals');
}

export async function getActiveJournalId(): Promise<string | null> {
  return await invoke('get_active_journal_id');
}

export async function addJournal(
  name: string,
  path: string,
  dbFilename?: string,
): Promise<JournalConfig> {
  return await invoke('add_journal', { name, path, dbFilename });
}

/**
 * A ready-to-use folder for a new journal, created by the backend if it does not exist yet.
 * Non-Flatpak platforms use this to pre-fill a native save dialog's `defaultPath`; Flatpak's
 * dialog-free create form pre-fills its Location field from this instead (KI-10).
 */
export async function getDefaultJournalDir(): Promise<string> {
  return await invoke('get_default_journal_dir');
}

/**
 * `deleteWaitingBackups` is the number of waiting backups that the user agreed to delete. The
 * backend refuses the removal when more of them wait.
 */
export async function removeJournal(
  id: string,
  deleteSafetyBackups: boolean,
  deleteWaitingBackups: number,
): Promise<boolean> {
  return invoke<boolean>('remove_journal', { id, deleteSafetyBackups, deleteWaitingBackups });
}

export async function renameJournal(id: string, name: string): Promise<void> {
  await invoke('rename_journal', { id, name });
}

export async function switchJournal(id: string): Promise<void> {
  await invoke('switch_journal', { id });
}
