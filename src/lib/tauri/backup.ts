import { invoke } from '@tauri-apps/api/core';

/**
 * A snapshot's manifest record.
 *
 * Field names are snake_case because these come straight off the Rust `SnapshotMeta`, which
 * is also the on-disk `manifest.json` record — renaming here would put the wire format and
 * the file format out of step for no gain.
 *
 * Everything here is readable without a key. `verified: false` means "the live master key
 * has not been confirmed against this snapshot", not "we do not know what is inside" — the
 * counts and dates are read from plaintext columns either way.
 */
export interface SnapshotMeta {
  /** Generated file name inside the backups directory. Never a path. */
  file_name: string;
  /** RFC 3339 UTC instant. */
  created_at: string;
  trigger: SnapshotTrigger;
  byte_size: number;
  sqlite_change_counter: number | null;
  db_schema_version: number | null;
  app_version: string | null;
  entry_count: number | null;
  /** `[earliest, latest]` `YYYY-MM-DD` entry dates present in the snapshot. */
  entry_date_range: [string, string] | null;
  /** Auth-slot *types* only (`password` / `keypair` / `auto`) — never user-chosen labels. */
  auth_slot_types: string[];
  verified: boolean;
}

/**
 * Why a snapshot was taken. `destructive` carries the operation name; the rest are unit
 * variants, which is how serde renders a Rust enum with one newtype variant.
 */
export type SnapshotTrigger =
  'unlock' | 'lock' | 'migration' | 'manual' | 'pre_restore' | 'adopted' | { destructive: string };

/** A snapshot attempt that failed. Carries no message by design — see the Rust doc comment. */
export interface BackupFailure {
  at: string;
  trigger: SnapshotTrigger;
}

/** Aggregate state of one journal's backups directory. */
export interface BackupHealth {
  snapshot_count: number;
  verified_count: number;
  total_bytes: number;
  budget_bytes: number;
  budget_exceeded: boolean;
  newest_created_at: string | null;
  oldest_created_at: string | null;
  last_failure: BackupFailure | null;
  directory_accessible: boolean;
  recent: number;
  daily_days: number;
  weekly_weeks: number;
  monthly_months: number;
}

/** Snapshots plus health in one read, for the pre-auth view. */
export type StoreKind = 'user' | 'safety';
export interface BackupRef {
  journal_key: string;
  store: StoreKind;
  file_name: string;
}
export interface BackupOverview {
  journal_key: string;
  journal_id: string | null;
  enabled: boolean;
  user: StoreOverview;
  safety: StoreOverview;
}
export async function setUserBackupsEnabled(journalId: string, enabled: boolean): Promise<void> {
  await invoke('set_user_backups_enabled', { journalId, enabled });
}
/** `folder_unavailable`: some backups are in a selected folder that cannot be used now. */
export async function deleteUserBackups(
  journalId: string,
): Promise<{ deleted: number; failed: number; folder_unavailable: boolean }> {
  return invoke('delete_user_backups', { journalId });
}

/** A snapshot row of a list. */
export interface ListedSnapshot extends SnapshotMeta {
  /** The backup is still on this device and waits for the selected folder. */
  pending: boolean;
  /** The file in the selected folder is not the one that the app wrote. */
  damaged: boolean;
}

/** The result of the last copy to the selected folder. */
export type CopyStatus =
  'published' | 'unavailable' | 'not_our_store' | 'full' | 'denied' | 'corrupt' | 'cancelled';

/** The state of a folder that the user selected. Never contains its path. */
export interface ExternalBackupState {
  status: CopyStatus | null;
  /** RFC 3339 UTC instant of the last successful copy. */
  last_copy_at: string | null;
  /** How many backups wait on this device for the folder. */
  pending: number;
  copying: boolean;
}

export interface StoreOverview {
  error: boolean;
  snapshots: ListedSnapshot[];
  health: BackupHealth;
  /** `null` when the store is in its default place. */
  external: ExternalBackupState | null;
}

/** Where the backups of a journal are. Do not show these paths on the lock screen. */
export interface BackupPlaces {
  /** The folder that the user selected, or `null` for the default place. */
  selected: string | null;
  /** The folder with the user backups. `null` when the saved journal path is not usable here. */
  user: string | null;
  /** `null` when there are no safety backups. */
  safety: string | null;
  /** Backups that are only on this device, or `null` when none waits. */
  waiting: { path: string; count: number } | null;
}

export async function getBackupPlaces(journalId: string): Promise<BackupPlaces> {
  return await invoke<BackupPlaces>('get_backup_places', { journalId });
}

export type BackupFolderWarning = 'local_only' | 'app_data';

export interface BackupFolderChange {
  /** `false` when the folder was already the current one, for example after a repair. */
  changed: boolean;
  warnings: BackupFolderWarning[];
  moved: number;
  left: number;
  /** The previous folder could not be used, so its backups are still there. */
  old_unavailable: boolean;
}

/**
 * Keeps the user backups in `folder`, or in the default place when it is `null`.
 *
 * The current folder again repairs the store in it. `rebuild` writes a new list of backups
 * where the old one is damaged.
 */
export async function setUserBackupsFolder(
  journalId: string,
  folder: string | null,
  moveExisting: boolean,
  rebuild: boolean,
): Promise<BackupFolderChange> {
  return await invoke<BackupFolderChange>('set_user_backups_folder', {
    journalId,
    folder,
    moveExisting,
    rebuild,
  });
}

/** Tries the selected folder again. Works while the journal is locked. */
export async function refreshUserBackups(): Promise<void> {
  await invoke('refresh_user_backups');
}

/** Lists the active journal's snapshots, newest first. */
export async function listBackups(): Promise<ListedSnapshot[]> {
  return await invoke<ListedSnapshot[]>('list_backups');
}

/**
 * Snapshots plus health, readable while the journal is locked.
 *
 * This is what the unlock screen calls. It opens no database and needs no key, so it still
 * answers when the journal itself will not — which is the case it exists for.
 */
export async function listBackupsUnauthenticated(): Promise<BackupOverview> {
  return await invoke<BackupOverview>('list_backups_unauthenticated');
}

/** Aggregate state of the active journal's backups directory. */
export async function getBackupOverview(): Promise<BackupOverview> {
  return listBackupsUnauthenticated();
}
export async function getBackupHealth(): Promise<BackupHealth> {
  return await invoke<BackupHealth>('get_backup_health');
}

/**
 * Takes a snapshot on demand. Always writes one — manual snapshots skip the rate limits.
 * `pending` means that the backup exists on this device and waits for the selected folder.
 */
export async function createBackupNow(): Promise<{ snapshot: SnapshotMeta; pending: boolean }> {
  return await invoke('create_backup_now');
}

/**
 * Re-checks one snapshot against the live master key, returning the updated record.
 *
 * A snapshot that fails is reported, not deleted: it may still be readable with the
 * credential it was taken with.
 */
export async function verifyBackup(reference: BackupRef): Promise<SnapshotMeta> {
  return await invoke<SnapshotMeta>('verify_backup', { reference });
}

/** Deletes one snapshot. Requires an unlocked journal. */
export async function deleteBackup(reference: BackupRef): Promise<void> {
  await invoke('delete_backup', { reference });
}

/** What a completed restore attempt looked like. */
export interface RestoreSummary {
  /** Always `true` when this promise resolves — a failed or rolled-back restore rejects. */
  restored: boolean;
  /** The safety snapshot taken before the restore began. */
  safety_store?: StoreKind;
  safety_snapshot: string | null;
  /**
   * The safety snapshot's timestamp, alongside its filename. Lets the success message name
   * the safety snapshot directly from this result, without depending on a subsequent
   * `listBackups`/`getBackupHealth` refresh succeeding.
   */
  safety_snapshot_created_at: string | null;
}

/**
 * Rolls the live journal back to one snapshot.
 *
 * Takes a safety snapshot of the current state first, then performs an atomic file swap and
 * reopens the journal — no password or key file is asked for, since the master key never
 * changes across a password change. Rejects if the target cannot be restored (an unreadable,
 * too-old, or undecryptable snapshot); the journal is left unchanged in that case. A failure
 * discovered after the swap has begun is automatically rolled back to the safety snapshot
 * before this rejects, so the journal is never left mid-restore.
 */
export async function restoreBackup(reference: BackupRef): Promise<RestoreSummary> {
  return await invoke<RestoreSummary>('restore_backup', { reference });
}

/**
 * Opens the backups folder in the OS file manager.
 *
 * The path is resolved in Rust and never crosses the IPC boundary.
 */
export async function revealBackupsFolder(journalKey: string, store: StoreKind): Promise<void> {
  await invoke('reveal_backups_folder', { journalKey, store });
}

/**
 * Whether a snapshot still accepts the credential the live journal accepts.
 *
 * A password change re-wraps the master key in the journal only, so every snapshot taken
 * beforehand still opens with the *old* password. Reading this before prompting is what
 * turns "this backup is broken" into "this backup needs the password you used then".
 */
export interface BackupCredentialReport {
  /** Auth-slot *types* the snapshot accepts. Never user-chosen labels. */
  snapshot_slot_types: string[];
  live_slot_types: string[];
  differs_from_live: boolean;
  /** `false` when the live journal could not be read, which makes the comparison moot. */
  compared: boolean;
}

/** One entry inside an opened snapshot. Title and a short preview only — never full text. */
export interface BackupEntry {
  id: number;
  date: string;
  title: string;
  preview: string;
}

/** The result of opening a snapshot for reading. */
export interface OpenBackupInfo {
  file_name: string;
  credential_differs: boolean;
}

/** Checks a snapshot's credentials against the live journal's. Needs no key. */
export async function checkBackupCredentials(
  reference: BackupRef,
): Promise<BackupCredentialReport> {
  return await invoke<BackupCredentialReport>('check_backup_credentials', { reference });
}

/**
 * Opens a snapshot read-only, ready for {@link listBackupEntries}.
 *
 * Pass a password, or a key-file path, or neither — a journal with no password uses this
 * device's key. The snapshot is never migrated, never written to, and never registered as a
 * journal, and locking the journal closes it.
 *
 * Requires the live journal to be unlocked: this decrypts entry content, and the pre-auth
 * panel exists to report that backups exist, not to read them. A backup needing an older
 * password is still reachable — unlock with today's password, open the backup with the old
 * one.
 */
export async function openBackupReadonly(
  reference: BackupRef,
  credential?: { password?: string; keyPath?: string },
): Promise<OpenBackupInfo> {
  return await invoke<OpenBackupInfo>('open_backup_readonly', {
    reference,
    password: credential?.password ?? null,
    keyPath: credential?.keyPath ?? null,
  });
}

/** Lists the open snapshot's entries, newest first. */
export async function listBackupEntries(): Promise<BackupEntry[]> {
  return await invoke<BackupEntry[]>('list_backup_entries');
}

/** Whether a snapshot entry's counterpart exists in the live journal, and how it compares. */
export type EntryMatchStatus = 'missing' | 'shorter_in_live' | 'present';

/** One snapshot entry as the restore picker shows it: {@link BackupEntry}'s fields plus a
 * status against the live journal. Matched by date + title — entry ids are not stable across
 * databases. */
export interface BackupEntryDiff extends BackupEntry {
  status: EntryMatchStatus;
}

/**
 * Lists the open snapshot's entries alongside their status against the live journal —
 * missing, shorter, or already present.
 */
export async function listBackupEntriesWithStatus(): Promise<BackupEntryDiff[]> {
  return await invoke<BackupEntryDiff[]>('list_backup_entries_with_status');
}

/** What one call to {@link restoreEntriesFromBackup} did. */
export interface RestoreEntriesSummary {
  /** How many of the requested entries were added. Always `restored_ids.length`. */
  added_count: number;
  /** Snapshot ids of the entries that were added. */
  restored_ids: number[];
  /** Snapshot id of the entry that stopped the restore; the entries after it were not tried. */
  failed_entry_id: number | null;
  /** Raw backend error for that entry. Pass it through `mapTauriError` before display. */
  error: string | null;
}

/**
 * Copies the selected entries out of the open snapshot and into the live journal.
 *
 * Never overwrites: each restored entry is added alongside whatever the live journal already
 * holds on that date, never replacing it. Nothing here writes a file — every intermediate
 * value (resolved image data, decrypted tag names) lives in memory only.
 *
 * Stops at the first entry that fails and still resolves: the summary names the entries that
 * were added (`restored_ids`) and the one that failed. A rejection means nothing was added.
 */
export async function restoreEntriesFromBackup(entryIds: number[]): Promise<RestoreEntriesSummary> {
  return await invoke<RestoreEntriesSummary>('restore_entries_from_backup', { entryIds });
}

/** Closes the open snapshot and forgets its key. Closing nothing is not an error. */
export async function closeBackup(): Promise<void> {
  await invoke('close_backup');
}
