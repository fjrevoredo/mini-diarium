import { invoke } from '@tauri-apps/api/core';
import type { JournalConfig } from './journals';

export type SignInType = 'password' | 'keypair' | 'auto';

/** A checked copy of a backup file that waits for a name and a place. */
export interface JournalRecovery {
  token: string;
  /** RFC 3339 UTC instant of the backup, when the file name contains it. */
  created_at: string | null;
  sign_in_types: SignInType[];
  require_all_auth: boolean;
}

/** Copies and checks a backup file. The file itself is only read. */
export async function prepareJournalRecovery(path: string): Promise<JournalRecovery> {
  return await invoke<JournalRecovery>('prepare_journal_recovery', { path });
}

/**
 * Writes the prepared journal to a new file, adds it to the list and selects it. After an
 * error the recovery stays open for another try.
 */
export async function finishJournalRecovery(
  token: string,
  name: string,
  folder: string,
  filename: string,
): Promise<JournalConfig> {
  return await invoke<JournalConfig>('finish_journal_recovery', { token, name, folder, filename });
}

/** Deletes the prepared copy. */
export async function cancelJournalRecovery(token: string): Promise<void> {
  await invoke('cancel_journal_recovery', { token });
}
