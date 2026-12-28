import { defaultT, type T } from '../i18n';
import { visibleText } from './untrusted-text';
import { describePluginMessage } from './plugin-errors';

/** Backend messages that have fixed texts. */
const EXACT_MESSAGES: Readonly<Record<string, Parameters<T>[0] | undefined>> = {
  'Journal location is not reachable': 'errors.journalUnreachable',
  'The backup folder is not available': 'errors.backupFolder.unavailable',
  'The backup folder does not answer': 'errors.backupFolder.unavailable',
  'The backup folder does not hold the backups of this journal': 'errors.backupFolder.notOurs',
  'The backup folder contains a link in place of the backups': 'errors.backupFolder.notOurs',
  'The backup folder does not allow this change': 'errors.backupFolder.denied',
  'The copy of the backup is damaged': 'errors.backupFolder.copyFailed',
  'The backup could not be copied to this device': 'errors.backupFolder.copyFailed',
  'The backup folder operation was cancelled': 'errors.backupFolder.cancelled',
  'Another operation uses the backup folder now': 'errors.backupFolder.busy',
  'This backup is being copied now. Try again later': 'errors.backupFolder.busy',
  'The backups changed during the copy': 'errors.backupFolder.busy',
  'The backup folder is not available and too many backups wait for it':
    'errors.backupFolder.tooManyWaiting',
  'The backup folder does not exist': 'errors.backupFolder.missing',
  'This folder is available only for a short time': 'errors.backupFolder.temporaryAccess',
  'This folder already holds data of the app': 'errors.backupFolder.inUse',
  'The backup folder holds the backups of another journal': 'errors.backupFolder.otherJournal',
  'The list of backups in this folder is damaged': 'errors.backupFolder.listDamaged',
  'This backup was changed outside the app or is damaged': 'errors.backupFolder.backupDamaged',
  'The backup list could not be saved': 'errors.backupFolder.listNotSaved',
  'Backups that wait on this device were not confirmed': 'errors.backupFolder.waitingNotConfirmed',
  'Snapshot not found': 'errors.backupFolder.backupNotFound',
  'This file is not a journal backup': 'errors.recovery.notABackup',
  'This file is too large for a journal backup': 'errors.recovery.tooLarge',
  'This backup file is damaged': 'errors.recovery.damaged',
  'This backup has no sign-in method': 'errors.recovery.noSignIn',
  'This backup opens only on the device that made it, and this device has no key for it':
    'errors.recovery.otherDevice',
  'A file with this name already exists in the folder': 'errors.recovery.targetExists',
  'The backup file cannot be read': 'errors.recovery.unreadable',
  'The journal cannot be saved in this folder': 'errors.recovery.cannotSave',
  'This recovery is no longer open. Select the backup file again': 'errors.recovery.expired',
  'The plugins folder could not be opened': 'errors.plugin.folderNotOpened',
  'The operation was cancelled': 'errors.jobCancelled',
  'Another import or export is running': 'errors.jobRunning',
  'There is not enough free disk space': 'errors.diskSpace',
  'Journal session changed': 'errors.sessionChanged',
};

const UNREADABLE_PICTURE =
  /^picture (\d+) of entry (\d+) \((\d{4}-\d{2}-\d{2})\) of the import cannot be read/i;

/** Whether an import stopped only because it could not read a picture. */
export function isUnreadablePicture(err: unknown): boolean {
  return UNREADABLE_PICTURE.test(err instanceof Error ? err.message : String(err));
}

/** Whether a folder change failed only because the list of backups in the folder is damaged. */
export function isDamagedBackupList(err: unknown): boolean {
  return (
    (err instanceof Error ? err.message : err) === 'The list of backups in this folder is damaged'
  );
}

/**
 * Maps raw Tauri/Rust error strings to user-friendly translated messages.
 * Prevents filesystem paths and system internals from leaking into the UI.
 *
 * @param err   - The raw error value thrown by a Tauri invoke() call.
 * @param t     - The translator function from useI18n(). Components should pass
 *                their own `t` so the message is returned in the active locale.
 *                State modules (auth.ts etc.) that lack access to useI18n() may
 *                omit this argument; defaultT (English) is used as a fallback.
 *
 * ## Rule: always use mapTauriError before displaying Tauri errors
 *
 * Every catch block that calls setError() with a value from a Tauri invoke()
 * must route through this function. Direct patterns like:
 *
 *   setError(err instanceof Error ? err.message : String(err))
 *   setError(String(err))
 *   setError(err.message)
 *
 * are prohibited at UI call sites — they bypass path and internals stripping.
 * Correct usage: `setError(mapTauriError(err, t))`
 *
 * Enforcement: grep for the patterns above in src/**\/*.tsx outside this file to
 * catch regressions, e.g.:
 *   rg "setError\(err instanceof Error|setError\(String\(err|setError\(err\.message" src
 */
export function mapTauriError(err: unknown, t: T = defaultT): string {
  // State modules map to English and keep the backend error as the cause. Only the cause can
  // be translated to the active locale.
  if (err instanceof Error && err.cause) return mapTauriError(err.cause, t);

  const raw = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);

  const exact = EXACT_MESSAGES[raw];
  if (exact) return t(exact);

  const picture = UNREADABLE_PICTURE.exec(raw);
  if (picture) {
    const [, number, entry, date] = picture;
    return t('errors.importPicture', { picture: number, entry, date });
  }

  // Before the patterns below: the message of a script that does not compile can hold any text,
  // also slashes and words such as "schema". It shows as it is, because the user needs it.
  const plugin = describePluginMessage(raw, t);
  if (plugin) return plugin;

  if (/backup disk full/i.test(raw)) return t('prefs.backups.diskFull');
  // Forward-compatibility guard (TODO-0122): a journal or backup written by a newer app.
  // Must stay ahead of the generic internal-error bucket below.
  if (/journal requires a newer version/i.test(raw)) {
    return t('errors.journalTooNew');
  }
  if (/backup requires a newer version/i.test(raw)) {
    return t('errors.backupTooNew');
  }

  // Auth errors — safe to pass through, already user-friendly
  if (/wrong password|invalid password|incorrect password/i.test(raw)) {
    return t('errors.incorrectPassword');
  }
  if (/cannot decrypt|decryption failed|failed to decrypt/i.test(raw)) {
    return t('errors.decryptionFailed');
  }
  if (/journal (must be|is not) unlocked/i.test(raw)) {
    return t('errors.journalNotUnlocked');
  }
  // Per-entry lock rejection (save/delete of a locked entry) — localize the raw string.
  if (/^entry is locked$/i.test(raw)) {
    return t('errors.entryLocked');
  }
  // Daily headings
  if (/^the daily headings of this journal could not be read$/i.test(raw)) {
    return t('errors.dailyHeadingsUnreadable');
  }
  if (/^too many daily headings/i.test(raw)) {
    return t('errors.dailyHeadingsTooMany');
  }
  if (/^a daily heading (must not be empty|must be one line of text)$/i.test(raw)) {
    return t('errors.dailyHeadingInvalid');
  }
  if (/^a daily heading is too long/i.test(raw)) {
    return t('errors.dailyHeadingTooLong');
  }
  if (/^failed to (save|query|encode|encrypt) daily headings/i.test(raw)) {
    return t('errors.internalError');
  }
  // Attachment validation (TODO-0114) — localize the raw backend strings.
  if (/^attachment is too large/i.test(raw)) {
    return t('errors.attachmentTooLarge');
  }
  if (/^attachment file is empty$/i.test(raw)) {
    return t('errors.attachmentEmpty');
  }
  if (/^attachment path is not a file$/i.test(raw)) {
    return t('errors.attachmentNotAFile');
  }
  if (/^this location is used by the journal/i.test(raw)) {
    return t('errors.attachmentProtectedDestination');
  }
  if (/^journal selection changed$/i.test(raw)) return t('prefs.backups.selectionChanged');
  if (
    /^(some backups could not be deleted|invalid backup directory|cannot remove backup manifest)$/i.test(
      raw,
    )
  )
    return t('prefs.backups.deleteFailed');
  if (/^automatic backups are enabled$/i.test(raw)) return t('prefs.backups.disableBeforeDelete');
  if (/^wrong backup store$/i.test(raw)) return t('prefs.backups.loadError');
  if (/^the journal changed during the export$/i.test(raw)) {
    return t('errors.exportJournalChanged');
  }
  if (/^no entries match the filter$/i.test(raw)) return t('errors.exportNoEntries');
  const partly = /^the export replaced (\d+) of (\d+) files in the assets folder/i.exec(raw);
  if (partly) return t('errors.exportAssetsPartly', { done: partly[1], total: partly[2] });
  const tooLarge =
    /^(the entries are|an entry is) too large for .* \((\d+) MB is the limit\)/i.exec(raw);
  if (tooLarge) {
    const all = tooLarge[1].toLowerCase() === 'the entries are';
    return t(all ? 'errors.exportListTooLarge' : 'errors.exportEntryTooLarge', {
      limit: tooLarge[2],
    });
  }
  if (/^the file is not a utf-8 text/i.test(raw)) return t('errors.importNotUtf8');
  if (/^the import stopped because of an internal error$/i.test(raw)) {
    return t('errors.internalError');
  }
  const longText =
    /^a (?:text|line) in the file is too (?:large|long)\. maximum supported size is (\d+) MB/i.exec(
      raw,
    );
  if (longText) return t('errors.importTextTooLarge', { limit: longText[1] });
  const largeEntry =
    /^entry (\d+) of the import is too large\. maximum supported size is (\d+) MB/i.exec(raw);
  if (largeEntry) {
    return t('errors.importEntryTooLarge', { entry: largeEntry[1], limit: largeEntry[2] });
  }
  if (/^the journal changed during the import$/i.test(raw)) {
    return t('errors.importJournalChanged');
  }
  const badDate = /^entry (\d+) of the import has an invalid date/i.exec(raw);
  if (badDate) return t('errors.importInvalidDate', { entry: badDate[1] });
  if (/^attachment not found$/i.test(raw)) {
    return t('errors.attachmentNotFound');
  }
  if (/^destination file must have/i.test(raw)) {
    return t('errors.attachmentExtensionMismatch');
  }
  // Password replacement with a key file (TODO-0165). "Invalid key file: the file is too
  // large" must be caught here, ahead of the generic import-size pass-through below.
  if (/^invalid key file/i.test(raw)) {
    return t('errors.keyFileInvalid');
  }
  if (/^key file must be a \.key or \.txt file$/i.test(raw)) {
    return t('errors.keyFileExtension');
  }
  if (/^key file does not match any registered key$/i.test(raw)) {
    return t('errors.keyFileNotAccepted');
  }
  if (/^password replacement with a key file is not available/i.test(raw)) {
    return t('errors.keyFileReplacementPolicy');
  }
  if (/^the journal changed before the password was replaced/i.test(raw)) {
    return t('errors.passwordReplaceJournalChanged');
  }
  // Master-key rotation and the restore guard that follows it.
  if (/^the credentials do not unlock this journal$/i.test(raw)) {
    return t('errors.rotationProof');
  }
  if (/^the journal password is required$/i.test(raw)) {
    return t('errors.rotationPasswordRequired');
  }
  if (/^the device key of this journal is not available$/i.test(raw)) {
    return t('errors.rotationAutoKeyRequired');
  }
  if (/^the journal changed before the encryption key was replaced/i.test(raw)) {
    return t('errors.rotationJournalChanged');
  }
  if (/^the encryption key of this journal was replaced in another window/i.test(raw)) {
    return t('errors.keyReplacedElsewhere');
  }
  if (/^the safety backup could not be created/i.test(raw)) {
    return t('errors.rotationSnapshotFailed');
  }
  if (/^this backup uses an older key or password format/i.test(raw)) {
    return t('errors.restoreOlderKeyFormat');
  }
  if (/cannot remove.*(last|only)|minimum.*auth|last.*auth/i.test(raw)) {
    return t('errors.cannotRemoveLastAuth');
  }
  // File-size error from import size limit — already user-friendly, pass through
  if (/file is too large/i.test(raw)) {
    return visibleText(raw);
  }

  // Journal-location rejections from add_journal — specific causes, not permission problems
  if (/temporary sandbox location/i.test(raw)) {
    return t('errors.portalPathRejected');
  }
  if (/is a backup snapshot/i.test(raw)) {
    return t('errors.backupFileRejected');
  }
  if (/already in your list/i.test(raw)) {
    return t('errors.journalAlreadyRegistered');
  }
  if (/^invalid journal filename$/i.test(raw)) {
    return t('errors.invalidJournalFilename');
  }
  // reveal_backups_folder with nothing inside the journal's own backups folder (TODO-0113).
  if (/^(the backups folder does not exist yet|there are no backups to show yet)$/i.test(raw)) {
    return t('errors.noBackupsYet');
  }

  // Filesystem errors — strip paths / OS details
  if (/failed to (read|write|open|access) key file/i.test(raw)) {
    return /write/i.test(raw) ? t('errors.cannotSaveKeyFile') : t('errors.cannotReadKeyFile');
  }
  // Database-layer failures. This must precede the filesystem bucket: a rusqlite error is
  // routinely phrased "Failed to create schema: disk I/O error", and matching `failed to
  // create` first labelled it a permissions problem — the mislabelling that hid a Flathub
  // user's real failure for weeks. rusqlite's Display text never contains the word "sqlite",
  // so the schema and disk-I/O phrasings have to be matched explicitly.
  if (
    /rusqlite|sqlite|argon2/i.test(raw) ||
    /schema|disk i\/o error|database (is locked|disk image|or disk is full)/i.test(raw)
  ) {
    return t('errors.internalError');
  }
  if (/failed to (read|write|create|copy|open)/i.test(raw) || /os error \d+/i.test(raw)) {
    return t('errors.fileOperationFailed');
  }

  // If no sensitive patterns found, pass the message through as-is
  if (!(/[/\\]/.test(raw) || /os error/i.test(raw))) {
    // The message can be the error of a plugin script.
    return visibleText(raw);
  }

  return t('errors.unexpectedError');
}
