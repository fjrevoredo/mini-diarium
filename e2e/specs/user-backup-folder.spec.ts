/**
 * E2E test: user backups in a folder that the user selects, and recovery of a journal from a
 * backup file in it.
 *
 * The second test uses the backup files that the first one made. The native file dialogs are
 * answered in the WebView (`answerFileDialogs`); everything behind them is the real app.
 */

import { createHash } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  answerFileDialogs,
  authenticate,
  closePreferences,
  connectToApp,
  dismissOnboardingTour,
  invokeCommand,
  openBackups,
  waitForRemoved,
} from './helpers';

const PASSWORD = 'e2e-test-password-123'; // the journal is shared with the other specs
const ENTRY_TITLE = 'User backup folder E2E entry';
const testId = (id: string) => `[data-testid="${id}"]`;
const pendingRows = `${testId('backups-section-user')} ${testId('backups-item-pending')}`;

const root = mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-backups-'));
const chosen = join(root, 'chosen');
const away = join(root, 'away');
let journalId = '';

const hash = (path: string) => createHash('sha256').update(readFileSync(path)).digest('hex');

/** The folder of this journal inside the selected folder. */
const store = () => join(chosen, `fenmark-${journalId}`);

/** The complete backup files in the selected folder, oldest first. */
function backupFiles(): string[] {
  if (!existsSync(store())) return [];
  return readdirSync(store())
    .filter((name) => /^backup-.*\.db$/.test(name))
    .sort()
    .map((name) => join(store(), name));
}

async function backUpNow(): Promise<void> {
  const button = testId('backups-create-button');
  await $(button).waitForEnabled();
  await $(button).click();
  await $(button).waitForEnabled({ timeout: 30000 });
}

async function lock(): Promise<void> {
  await $(testId('lock-journal-button')).waitForClickable();
  await $(testId('lock-journal-button')).click();
  await $(testId('password-unlock-input')).waitForDisplayed();
}

/** Windows refuses to rename a folder while the app or a virus scanner has a file open in it. */
async function renameFolder(from: string, to: string): Promise<void> {
  await browser.waitUntil(
    () => {
      try {
        renameSync(from, to);
        return true;
      } catch {
        return false;
      }
    },
    { timeout: 15000, timeoutMsg: `Could not rename ${from}` },
  );
}

describe('User backup folder', function () {
  this.timeout(120000);

  before(() => {
    mkdirSync(chosen);
  });

  after(async () => {
    try {
      if (!journalId) return;
      if (existsSync(away) && !existsSync(chosen)) renameSync(away, chosen);
      // Leave the shared journal as the other specs expect it: selected, alone in the list, and
      // with its backups in the default folder.
      await invokeCommand('lock_diary').catch(() => undefined);
      await invokeCommand('switch_journal', { id: journalId });
      const journals = await invokeCommand<{ id: string }[]>('list_journals');
      for (const { id } of journals.filter((journal) => journal.id !== journalId)) {
        await invokeCommand('remove_journal', { id });
      }
      await invokeCommand('unlock_diary', { password: PASSWORD });
      await invokeCommand('set_user_backups_folder', {
        journalId,
        folder: null,
        moveExisting: false,
        rebuild: false,
      });
      await invokeCommand('lock_diary');
    } finally {
      rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  });

  it('keeps backups on this device while the folder is away and copies them later', async () => {
    await connectToApp();
    await authenticate(PASSWORD);
    await dismissOnboardingTour();
    journalId = (await invokeCommand<{ journal_id: string }>('list_backups_unauthenticated'))
      .journal_id;
    expect(journalId).toBeTruthy();

    // Select the folder. The app asks about existing backups only when there are some.
    await openBackups();
    await answerFileDialogs(chosen);
    await $(testId('backup-folder-change')).click();
    await browser.waitUntil(
      async () => {
        const leave = $(testId('backup-folder-leave'));
        if (await leave.isDisplayed().catch(() => false)) await leave.click();
        return (await $(testId('backup-folder-path')).getText()) === `Location: ${store()}`;
      },
      { timeout: 20000, timeoutMsg: 'The selected folder did not become the backup folder' },
    );
    await waitForRemoved(testId('backup-folder-leave'), 'The move question did not close');

    await backUpNow();
    await browser.waitUntil(() => backupFiles().length === 1, {
      timeout: 20000,
      timeoutMsg: 'The first backup did not reach the selected folder',
    });
    await waitForRemoved(testId('backup-folder-waiting'), 'The first copy did not finish');
    await closePreferences();

    // The folder goes away. Work, a manual backup, a lock and an unlock must all go on.
    await renameFolder(chosen, away);
    await $(testId('title-input')).waitForDisplayed();
    await $(testId('title-input')).setValue(ENTRY_TITLE);
    await browser.pause(2500); // the autosave debounce
    await openBackups();
    await backUpNow();
    await $(testId('backup-folder-waiting')).waitForDisplayed();
    await $(pendingRows).waitForDisplayed();
    await closePreferences();
    await lock();
    await authenticate(PASSWORD);
    await openBackups();
    await $(testId('backup-folder-waiting')).waitForDisplayed();
    // A missing folder must not come back as an empty one, which would hide a missing drive.
    expect(existsSync(chosen)).toBe(false);

    // The folder comes back.
    await renameFolder(away, chosen);
    await $(testId('backup-folder-retry')).waitForClickable();
    await $(testId('backup-folder-retry')).click();
    await browser.waitUntil(() => backupFiles().length >= 2, {
      timeout: 20000,
      timeoutMsg: 'The waiting backup did not reach the selected folder',
    });
    await browser.waitUntil(async () => !(await $(testId('backup-folder-waiting')).isExisting()), {
      timeout: 20000,
      timeoutMsg: 'The panel still shows waiting backups',
    });
    await waitForRemoved(pendingRows, 'A backup is still marked as waiting');
    await closePreferences();
  });

  it('recovers a journal from a backup file and leaves the file unchanged', async () => {
    const source = backupFiles().pop();
    if (!source) throw new Error('The first test left no backup file');
    const sourceHash = hash(source);
    const target = join(root, 'recovered.db');

    await lock();
    await $('button=← Back to Journals').click();
    await answerFileDialogs(source);
    await $(testId('recover-journal-button')).waitForClickable();
    await $(testId('recover-journal-button')).click();
    await $(testId('recover-journal-info')).waitForDisplayed();
    await $(testId('recover-journal-name')).setValue('Recovered E2E journal');
    await answerFileDialogs(target);
    await $(testId('recover-journal-location')).click();
    await $(testId('recover-journal-submit')).waitForEnabled();
    await $(testId('recover-journal-submit')).click();

    // The recovered journal is selected, and the password of the backup opens it.
    await $(testId('password-unlock-input')).waitForDisplayed();
    await expect($('span=Recovered E2E journal')).toBeDisplayed();
    await authenticate(PASSWORD);
    await $(testId('title-input')).waitForDisplayed();
    await browser.waitUntil(
      async () => (await $(testId('title-input')).getValue()) === ENTRY_TITLE,
      { timeout: 20000, timeoutMsg: 'The recovered journal does not show the entry' },
    );
    expect(existsSync(target)).toBe(true);
    expect(hash(source)).toBe(sourceHash);
  });
});
