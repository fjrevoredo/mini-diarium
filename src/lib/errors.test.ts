import { describe, expect, it, vi } from 'vitest';
import { isDamagedBackupList, mapTauriError } from './errors';
import { defaultT, type T } from '../i18n';

const en = (key: string) => defaultT(key as Parameters<typeof defaultT>[0]);

describe('mapTauriError', () => {
  describe('branch ordering', () => {
    // The regression this whole file exists for. A rusqlite failure is phrased
    // "Failed to create schema: …", which the filesystem bucket's `failed to create` pattern
    // matched first — reporting a database fault as a permissions problem. That mislabelling
    // is why a Flathub user's broken journal creation went undiagnosed for two weeks.
    it('reports a schema failure as an internal error, not a permissions problem', () => {
      const mapped = mapTauriError('Failed to create schema: disk I/O error');

      expect(mapped).toBe(en('errors.internalError'));
      expect(mapped).not.toBe(en('errors.fileOperationFailed'));
    });

    it('reports a schema-version failure as an internal error', () => {
      expect(mapTauriError('Failed to set schema version: database is locked')).toBe(
        en('errors.internalError'),
      );
    });

    it('still reports a genuine file failure as a file operation failure', () => {
      expect(mapTauriError('Failed to write config: Access is denied. (os error 5)')).toBe(
        en('errors.fileOperationFailed'),
      );
    });

    it('keeps the key-file branch ahead of the generic file branch', () => {
      expect(mapTauriError('Failed to read key file: os error 2')).toBe(
        en('errors.cannotReadKeyFile'),
      );
      expect(mapTauriError('Failed to write key file: os error 13')).toBe(
        en('errors.cannotSaveKeyFile'),
      );
    });
  });

  describe('journal-location rejections', () => {
    it('explains a rejected document-portal path', () => {
      expect(mapTauriError('Path is a temporary sandbox location')).toBe(
        en('errors.portalPathRejected'),
      );
    });

    it('explains a rejected backup snapshot', () => {
      expect(mapTauriError('Path is a backup snapshot')).toBe(en('errors.backupFileRejected'));
    });

    it('explains a journal that is already registered', () => {
      const mapped = mapTauriError('Journal is already in your list');

      expect(mapped).toBe(en('errors.journalAlreadyRegistered'));
      // Not a permissions problem — the filesystem bucket would be a lie here.
      expect(mapped).not.toBe(en('errors.fileOperationFailed'));
    });

    it('explains a refused journal filename', () => {
      expect(mapTauriError('Invalid journal filename')).toBe(en('errors.invalidJournalFilename'));
    });

    it('translates the cause of an error that a state module already mapped to English', () => {
      const german = vi.fn((key: string) => `de:${key}`) as unknown as T;
      const wrapped = new Error('English text', { cause: 'Journal location is not reachable' });
      expect(mapTauriError(wrapped, german)).toBe('de:errors.journalUnreachable');
    });

    it('explains a journal location that is not reachable', () => {
      expect(mapTauriError('Journal location is not reachable')).toBe(
        en('errors.journalUnreachable'),
      );
    });
  });

  describe('reveal_backups_folder with nothing to open', () => {
    it.each(['The backups folder does not exist yet', 'There are no backups to show yet'])(
      'localizes %j',
      (raw) => {
        expect(mapTauriError(raw)).toBe(en('errors.noBackupsYet'));
      },
    );

    it('uses the active locale, not the raw English string', () => {
      const t = ((key: string) => `translated:${key}`) as Parameters<typeof mapTauriError>[1];
      expect(mapTauriError('There are no backups to show yet', t)).toBe(
        'translated:errors.noBackupsYet',
      );
    });
  });

  describe('forward-compatibility guard', () => {
    it('maps a journal written by a newer app', () => {
      expect(
        mapTauriError(
          'This journal requires a newer version of the app. Update the app to open it.',
        ),
      ).toBe(en('errors.journalTooNew'));
    });

    it('maps a backup written by a newer app', () => {
      expect(
        mapTauriError(
          'This backup requires a newer version of the app. Update the app to inspect or restore it.',
        ),
      ).toBe(en('errors.backupTooNew'));
    });
  });

  describe('auth errors', () => {
    it('maps a wrong password', () => {
      expect(mapTauriError('Wrong password')).toBe(en('errors.incorrectPassword'));
    });

    it('maps a decryption failure', () => {
      expect(mapTauriError('Failed to decrypt entry')).toBe(en('errors.decryptionFailed'));
    });

    it('maps the locked-journal guard', () => {
      expect(mapTauriError('Journal must be unlocked')).toBe(en('errors.journalNotUnlocked'));
    });

    it('maps the per-entry lock rejection', () => {
      expect(mapTauriError('entry is locked')).toBe(en('errors.entryLocked'));
    });

    it('maps the attachment validation errors', () => {
      expect(mapTauriError('Attachment is too large. Maximum supported size is 20 MB.')).toBe(
        en('errors.attachmentTooLarge'),
      );
      expect(mapTauriError('Attachment file is empty')).toBe(en('errors.attachmentEmpty'));
      expect(mapTauriError('Attachment path is not a file')).toBe(en('errors.attachmentNotAFile'));
      expect(mapTauriError('Attachment not found')).toBe(en('errors.attachmentNotFound'));
      expect(mapTauriError('Destination file must have the .pdf extension')).toBe(
        en('errors.attachmentExtensionMismatch'),
      );
      expect(mapTauriError('Destination file must have no extension')).toBe(
        en('errors.attachmentExtensionMismatch'),
      );
    });

    it('maps the journal-protection and journal-changed errors', () => {
      expect(mapTauriError('This location is used by the journal and cannot be overwritten')).toBe(
        en('errors.attachmentProtectedDestination'),
      );
      expect(mapTauriError('The journal changed during the export')).toBe(
        en('errors.exportJournalChanged'),
      );
      expect(mapTauriError('No entries match the filter')).toBe(en('errors.exportNoEntries'));
      expect(mapTauriError('The journal changed during the import')).toBe(
        en('errors.importJournalChanged'),
      );
    });

    it('localizes the size limits and the partly replaced assets of an export', () => {
      const partly =
        'The export replaced 3 of 9 files in the assets folder and then failed: os error 5';
      expect(mapTauriError(partly)).toContain('replaced 3 of 9 files in the assets folder');
      expect(mapTauriError(partly)).not.toContain('os error');
      const list =
        'The entries are too large for this plugin (100 MB is the limit). Select a shorter period, or ask';
      expect(mapTauriError(list)).toContain(
        'entries are too large for this plugin. The limit is 100 MB',
      );
      const entry =
        'An entry is too large for a plugin (99 MB is the limit). Nothing was exported.';
      expect(mapTauriError(entry)).toContain(
        'An entry is too large for this plugin. The limit is 99',
      );
    });

    it.each([
      ['The file is not a UTF-8 text. Save it as UTF-8 and try again.', 'Nothing was imported.'],
      [
        'A text in the file is too large. Maximum supported size is 256 MB. Nothing was imported.',
        'A text in the file is too large. The limit is 256 MB.',
      ],
      [
        'A line in the file is too long. Maximum supported size is 16 MB. Nothing was imported.',
        'A text in the file is too large. The limit is 16 MB.',
      ],
      [
        'Entry 7 of the import is too large. Maximum supported size is 256 MB. Nothing was imported.',
        'Entry 7 of the file is too large. The limit is 256 MB.',
      ],
      ['The import stopped because of an internal error', en('errors.internalError')],
    ])('localizes the import error %s', (raw, shown) => {
      expect(mapTauriError(raw)).toContain(shown);
    });

    it('localizes the invalid import date and keeps the position of the entry', () => {
      const message = mapTauriError(
        'Entry 12 of the import has an invalid date. Dates must be real dates in the format YYYY-MM-DD. Nothing was imported.',
      );
      expect(message).toContain('Entry 12');
      expect(message).toContain('YYYY-MM-DD');
    });

    it('does not leak the path from an attachment write failure', () => {
      expect(mapTauriError('Failed to write attachment copy: Access is denied. (os error 5)')).toBe(
        en('errors.fileOperationFailed'),
      );
    });

    it('maps the last-auth-method guard', () => {
      expect(mapTauriError('Cannot remove the last auth method')).toBe(
        en('errors.cannotRemoveLastAuth'),
      );
    });
  });

  describe('password replacement with a key file', () => {
    it.each([
      ['Invalid key file: the file is too large', 'errors.keyFileInvalid'],
      ['Invalid key file: expected hex-encoded private key', 'errors.keyFileInvalid'],
      ['Invalid key file: expected 32-byte (64 hex char) private key', 'errors.keyFileInvalid'],
      ['Key file must be a .key or .txt file', 'errors.keyFileExtension'],
      ['Key file does not match any registered key', 'errors.keyFileNotAccepted'],
      [
        'Password replacement with a key file is not available while all authentication methods are required',
        'errors.keyFileReplacementPolicy',
      ],
      [
        'The journal changed before the password was replaced. Try again.',
        'errors.passwordReplaceJournalChanged',
      ],
    ])('maps %s', (raw, key) => {
      expect(mapTauriError(raw)).toBe(en(key));
    });

    it('maps the oversized key file ahead of the import-size pass-through', () => {
      expect(mapTauriError('Invalid key file: the file is too large')).not.toBe(
        'Invalid key file: the file is too large',
      );
    });
  });

  describe('master-key rotation', () => {
    it.each([
      ['The credentials do not unlock this journal', 'errors.rotationProof'],
      ['The journal password is required', 'errors.rotationPasswordRequired'],
      ['The device key of this journal is not available', 'errors.rotationAutoKeyRequired'],
      [
        'The journal changed before the encryption key was replaced. Try again.',
        'errors.rotationJournalChanged',
      ],
      [
        'The encryption key of this journal was replaced in another window. Lock the journal and unlock it again.',
        'errors.keyReplacedElsewhere',
      ],
      [
        'The safety backup could not be created, so the encryption key was not replaced. Check free space in the app data folder and try again.',
        'errors.rotationSnapshotFailed',
      ],
      ['Automatic backups are enabled', 'prefs.backups.disableBeforeDelete'],
      [
        'This backup uses an older key or password format and cannot replace the journal. You can still open it read-only and restore entries from it.',
        'errors.restoreOlderKeyFormat',
      ],
    ])('maps %s', (raw, key) => {
      expect(mapTauriError(raw)).toBe(en(key));
    });
  });

  describe('backup folder and recovery', () => {
    it.each([
      ['The backup folder does not answer', 'errors.backupFolder.unavailable'],
      ['The backup folder does not exist', 'errors.backupFolder.missing'],
      [
        'The backup folder holds the backups of another journal',
        'errors.backupFolder.otherJournal',
      ],
      ['This file is too large for a journal backup', 'errors.recovery.tooLarge'],
      ['The backup file cannot be read', 'errors.recovery.unreadable'],
      ['Backup disk full', 'prefs.backups.diskFull'],
    ])('maps %s', (raw, key) => {
      expect(mapTauriError(raw)).toBe(en(key));
    });

    it('recognizes only the damaged list as a reason to offer a new one', () => {
      expect(isDamagedBackupList('The list of backups in this folder is damaged')).toBe(true);
      expect(isDamagedBackupList(new Error('The list of backups in this folder is damaged'))).toBe(
        true,
      );
      expect(isDamagedBackupList('The backup folder is not available')).toBe(false);
    });
  });

  describe('daily headings', () => {
    it.each([
      ['The daily headings of this journal could not be read', 'errors.dailyHeadingsUnreadable'],
      ['Too many daily headings (at most 20)', 'errors.dailyHeadingsTooMany'],
      ['A daily heading must not be empty', 'errors.dailyHeadingInvalid'],
      ['A daily heading must be one line of text', 'errors.dailyHeadingInvalid'],
      ['A daily heading is too long (at most 200 characters)', 'errors.dailyHeadingTooLong'],
      ['Failed to save daily headings: attempt to write', 'errors.internalError'],
    ])('maps %s', (raw, key) => {
      expect(mapTauriError(raw)).toBe(en(key));
    });
  });

  describe('sanitization', () => {
    it('passes through a message that carries no path and no OS detail', () => {
      expect(mapTauriError('Journal already exists')).toBe('Journal already exists');
    });

    it('does not leak a path that reached no earlier branch', () => {
      const mapped = mapTauriError('Something odd at /home/jon/Diarys & Journals/diary.db');

      expect(mapped).toBe(en('errors.unexpectedError'));
      expect(mapped).not.toContain('/home/jon');
    });

    it('accepts an Error instance as well as a string', () => {
      expect(mapTauriError(new Error('Wrong password'))).toBe(en('errors.incorrectPassword'));
    });

    it('stringifies a non-Error, non-string value', () => {
      expect(mapTauriError(undefined)).toBe('undefined');
    });
  });
});
