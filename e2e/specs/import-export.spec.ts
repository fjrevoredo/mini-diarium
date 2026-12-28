/**
 * E2E test: import and export files through the dialogs, cancel them, and lock the journal while
 * one runs.
 *
 * The tests for Cancel and lock use plugin scripts that never end. The app must stop them, and
 * no test depends on the speed of the computer. The spec uses its own journal.
 */

import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  answerFileDialogs,
  authenticate,
  connectToApp,
  invokeCommand,
  openJournal,
  typeText,
  waitForRemoved,
} from './helpers';

const PASSWORD = 'e2e-import-password-123';
const testId = (id: string) => `[data-testid="${id}"]`;

const root = mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-import-'));
const files = join(root, 'files');
const inFiles = (name: string) => join(files, name);

const ENDLESS_IMPORT = `// @name: Endless import
// @type: import
// @extensions: txt
// @id: e2e-endless-import
fn parse() {
    add_entry(#{ date: "2001-01-01", title: "Never stored" });
    add_entry(#{ date: "2001-01-02", title: "Never stored" });
    loop { try { read_line(); } catch { } }
}
`;
const ENDLESS_EXPORT = `// @name: Endless export
// @type: export
// @extensions: txt
// @id: e2e-endless-export
fn format_entries() {
    write(next_entry().title);
    loop { }
}
`;

const ENTRIES = Array.from({ length: 300 }, (_, i) => ({
  date: new Date(Date.UTC(2002, 0, 1 + i)).toISOString().slice(0, 10),
  title: `Imported ${i}`,
  text: `<p>Text of day ${i}: <strong>ä & ö</strong></p>`.replace('&', '&amp;'),
}));

interface JsonExport {
  entries: { date: string; title: string; text: string }[];
}

let originalJournal: string | null = null;
let ownJournal = '';

const countEntries = async () =>
  (await invokeCommand<{ total_entries: number }>('get_statistics')).total_entries;

async function openDialog(kind: 'import' | 'export', format: string): Promise<void> {
  await $(testId('header-more-menu-trigger')).waitForClickable();
  await $(testId('header-more-menu-trigger')).click();
  await $(testId(`header-more-menu-${kind}-item`)).waitForClickable();
  await $(testId(`header-more-menu-${kind}-item`)).click();
  await $(testId(`${kind}-overlay`)).waitForDisplayed();
  const select = $(kind === 'import' ? '#format' : '#export-format');
  await browser.waitUntil(
    async () =>
      await browser.execute((id) => !!document.querySelector(id), `option[value="${format}"]`),
    { timeoutMsg: `The format ${format} is not in the list` },
  );
  await select.selectByAttribute('value', format);
}

async function startImport(format: string, file: string): Promise<void> {
  await openDialog('import', format);
  await answerFileDialogs(file);
  await $(testId('import-overlay')).$('button=Browse').click();
  const start = $(testId('import-overlay')).$('button=Start Import');
  await start.waitForEnabled();
  await start.click();
}

async function startExport(format: string, file: string): Promise<void> {
  await openDialog('export', format);
  await answerFileDialogs(file);
  const start = $(testId('export-overlay')).$('button=Start Export');
  await start.waitForEnabled();
  await start.click();
}

async function waitForText(selector: string, text: string): Promise<void> {
  let content = '';
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    content = await browser.execute(
      (sel: string) => document.querySelector(sel)?.textContent ?? '',
      selector,
    );
    if (content.includes(text)) return;
    await browser.pause(50);
  }
  throw new Error(`"${text}" did not appear in ${selector}, which has the text "${content}"`);
}

async function closeDialog(kind: 'import' | 'export'): Promise<void> {
  await $(testId(`${kind}-cancel-button`)).waitForClickable();
  await $(testId(`${kind}-cancel-button`)).click();
  await waitForRemoved(testId(`${kind}-overlay`), `The ${kind} dialog did not close`);
}

async function importJson(file: string): Promise<void> {
  await startImport('builtin:minidiary-json', file);
  await waitForText(testId('import-overlay'), 'Entries imported');
  await closeDialog('import');
}

async function installPlugin(name: string, script: string): Promise<void> {
  const filePath = join(root, name);
  writeFileSync(filePath, script);
  const { fingerprint } = await invokeCommand<{ fingerprint: string }>('inspect_plugin_file', {
    filePath,
  });
  await invokeCommand('install_plugin', { filePath, fingerprint, replace: true });
}

describe('Import and export', function () {
  this.timeout(120000);

  before(async () => {
    mkdirSync(files);
    mkdirSync(join(root, 'journal'));
    writeFileSync(inFiles('endless.txt'), 'one\ntwo\n');
    writeFileSync(
      inFiles('entries.json'),
      JSON.stringify({
        metadata: { version: '1' },
        entries: ENTRIES.map((entry, id) => ({ id, ...entry })),
      }),
    );

    await connectToApp();
    originalJournal = await invokeCommand<string | null>('get_active_journal_id');
    ownJournal = (
      await invokeCommand<{ id: string }>('add_journal', {
        name: 'Import E2E journal',
        path: join(root, 'journal'),
        dbFilename: null,
      })
    ).id;
    await invokeCommand('switch_journal', { id: ownJournal });
    await browser.refresh();
    await connectToApp();
    // The dialogs load their lists after the unlock.
    await installPlugin('endless-import.rhai', ENDLESS_IMPORT);
    await installPlugin('endless-export.rhai', ENDLESS_EXPORT);
    await openJournal(PASSWORD);
  });

  after(async () => {
    try {
      await invokeCommand('lock_diary').catch(() => undefined);
      for (const pluginId of ['rhai:e2e-endless-import', 'rhai:e2e-endless-export']) {
        await invokeCommand('remove_plugin', { pluginId }).catch(() => undefined);
      }
      if (originalJournal) await invokeCommand('switch_journal', { id: originalJournal });
      if (ownJournal) {
        await invokeCommand('remove_journal', { id: ownJournal, deleteSafetyBackups: true });
      }
    } finally {
      rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  });

  it('shows imported entries of the open day at once and keeps the open entry', async () => {
    const now = new Date();
    const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
      .map((part) => String(part).padStart(2, '0'))
      .join('-');
    const writeEntries = (name: string, titles: string[]) =>
      writeFileSync(
        inFiles(name),
        JSON.stringify({
          metadata: { version: '1' },
          entries: titles.map((title, id) => ({ id, date, title, text: `<p>${title}</p>` })),
        }),
      );
    const title = () => $(testId('title-input')).getValue();

    // The open day is empty, so the newest imported entry opens.
    writeEntries('today.json', ['Today one', 'Today two']);
    await importJson(inFiles('today.json'));
    await browser.waitUntil(async () => (await title()) === 'Today two', {
      timeoutMsg: 'The imported entry did not open',
    });

    await $(testId('entry-number-button-1')).click();
    await browser.waitUntil(async () => (await title()) === 'Today one');
    await $('.ProseMirror').click();
    await typeText('typed');

    writeEntries('today-more.json', ['Today three']);
    await importJson(inFiles('today-more.json'));
    await $(testId('entry-number-button-3')).waitForExist();
    expect(await $(testId('entry-number-button-1')).getAttribute('aria-current')).toBe('true');
    expect(await title()).toBe('Today one');
    await waitForText('.ProseMirror', 'typed');
  });

  it('exports to JSON what it imported, and imports that file again', async () => {
    const before = await countEntries();
    await importJson(inFiles('entries.json'));
    expect(await countEntries()).toBe(before + ENTRIES.length);

    const exported = inFiles('export.json');
    writeFileSync(exported, 'an older export');
    await startExport('builtin:json', exported);
    await waitForText(testId('export-overlay'), 'Entries exported');
    await closeDialog('export');
    const content = (path: string) =>
      (JSON.parse(readFileSync(path, 'utf8')) as JsonExport).entries
        .filter(({ title }) => title.startsWith('Imported '))
        .map(({ date, title, text }) => ({ date, title, text }));
    expect(content(exported)).toEqual(ENTRIES);

    await importJson(exported);
    const again = inFiles('export-again.json');
    await startExport('builtin:json', again);
    await waitForText(testId('export-overlay'), 'Entries exported');
    await closeDialog('export');
    // Each day now has the entry two times.
    expect(content(again)).toEqual(ENTRIES.flatMap((entry) => [entry, entry]));
  });

  it('exports only the entries of the selected tags and dates', async () => {
    const entry = (id: number, date: string, title: string, tags: string[]) => ({
      ...{ id, date, title, tags },
      text: `<p>${title}</p>`,
    });
    writeFileSync(
      inFiles('tagged.json'),
      JSON.stringify({
        metadata: { version: '1' },
        entries: [
          entry(1, '2003-01-10', 'Chosen one', ['e2e-trip']),
          entry(2, '2003-01-10', 'Other tag', ['e2e-work']),
          entry(3, '2003-02-10', 'Other day', ['e2e-trip']),
          entry(4, '2003-03-10', 'Chosen two', ['e2e-trip', 'e2e-work']),
        ],
      }),
    );
    await importJson(inFiles('tagged.json'));

    const target = inFiles('filtered.json');
    writeFileSync(target, 'an older export');
    const setDate = (date: string) =>
      browser.execute((value: string) => {
        const input = document.querySelector<HTMLInputElement>('#export-date')!;
        input.value = value;
        input.dispatchEvent(new Event('input', { bubbles: true }));
      }, date);
    const start = async (dates: string[]) => {
      await openDialog('export', 'builtin:json');
      await answerFileDialogs(target);
      await $('#export-filter').selectByAttribute('value', 'dates');
      for (const date of dates) {
        await setDate(date);
        await $(testId('export-add-date-button')).waitForEnabled();
        await $(testId('export-add-date-button')).click();
      }
      // The dialog loads the tags of the import when it opens.
      const tag = $(testId('export-tags')).$('label*=e2e-trip');
      await tag.waitForClickable();
      await tag.click();
      await $(testId('export-overlay')).$('button=Start Export').click();
    };

    await start(['2003-04-10']);
    await waitForText(testId('export-overlay'), 'No entries match the filter.');
    expect(readFileSync(target, 'utf8')).toBe('an older export');
    await closeDialog('export');

    await start(['2003-01-10', '2003-03-10']);
    await waitForText(testId('export-overlay'), 'Entries exported');
    // The start button is gone. The focus must not go back to the top of the dialog.
    await browser.waitUntil(() => $(testId('export-cancel-button')).isFocused(), {
      timeoutMsg: 'The close button did not get the focus after the export',
    });
    await closeDialog('export');
    const { entries } = JSON.parse(readFileSync(target, 'utf8')) as JsonExport;
    expect(entries.map(({ title }) => title)).toEqual(['Chosen one', 'Chosen two']);

    // The PDF export makes its pages from this HTML.
    const tags = await invokeCommand<{ id: number; name: string }[]>('get_all_tags');
    const print = (dates: string[]) =>
      invokeCommand<{ entries_exported: number; html: string }>('print_entries', {
        labels: {
          generated_label: '',
          tags_label: '',
          attachments_label: '',
          no_entries_label: '',
          months: Array(12).fill('Month'),
        },
        filter: {
          dates,
          tagIds: tags.filter(({ name }) => name === 'e2e-trip').map(({ id }) => id),
        },
      });
    const printed = await print(['2003-01-10', '2003-03-10']);
    expect(printed.entries_exported).toBe(2);
    expect(printed.html).toContain('Chosen two');
    expect(printed.html).not.toContain('Other');
    await expect(print(['2003-04-10'])).rejects.toThrow('No entries match the filter');
  });

  it('shows the progress and changes nothing after Cancel', async () => {
    const before = await countEntries();
    await startImport('rhai:e2e-endless-import', inFiles('endless.txt'));
    await waitForText(testId('job-progress'), 'Entries: 2');
    await $(testId('import-cancel-button')).click();
    await waitForText(testId('import-overlay'), 'The import was cancelled. Nothing was imported.');
    await closeDialog('import');
    expect(await countEntries()).toBe(before);

    const target = inFiles('kept.txt');
    writeFileSync(target, 'an older export');
    const names = readdirSync(files);
    await startExport('rhai:e2e-endless-export', target);
    await waitForText(testId('job-progress'), 'Entries: 1');
    await $(testId('export-cancel-button')).click();
    await waitForText(testId('export-overlay'), 'The export was cancelled. No file was saved.');
    await closeDialog('export');
    expect(readFileSync(target, 'utf8')).toBe('an older export');
    expect(readdirSync(files)).toEqual(names); // no temporary file
  });

  it('locks at once during an import, and says so on the unlock screen', async () => {
    const before = await countEntries();
    await startImport('rhai:e2e-endless-import', inFiles('endless.txt'));
    await waitForText(testId('job-progress'), 'Entries: 2');
    // The dialog covers the button. A click from a script starts the same lock as the idle timer.
    await browser.execute(
      (sel: string) => document.querySelector<HTMLElement>(sel)?.click(),
      testId('lock-journal-button'),
    );
    await $(testId('password-unlock-input')).waitForDisplayed();
    await $(testId('interrupted-job-notice')).waitForDisplayed();

    await authenticate(PASSWORD);
    await $(testId('lock-journal-button')).waitForDisplayed();
    expect(await countEntries()).toBe(before);
    expect(await $(testId('interrupted-job-notice')).isExisting()).toBe(false);
  });
});
