import { randomUUID } from 'node:crypto';
import { resolve } from 'node:path';
import { writeFileSync, unlinkSync } from 'node:fs';
import { chromium } from '@playwright/test';
import { inspect, validateSandbox } from './lifecycle.mjs';
import { claim, dataDir, dir, guard, readState } from './session.mjs';
import { withIPC } from './ipc.mjs';

const presets = ['empty', 'pair', 'multi', 'shared', 'attachment', 'snapshot', 'large'];
const date = '2026-01-02';
function requireCheck(ok, label) {
  if (!ok) throw new Error(label);
}

// A desktop session has one active journal and one IPC interceptor. Each
// operation must finish before the next one changes that shared state.
function inOrder(items, run) {
  const results = [];
  async function next(index) {
    if (index === items.length) return results;
    results.push(await run(items[index]));
    return next(index + 1);
  }
  return next(0);
}
function ipcChecks(page) {
  return inOrder(['request', 'response', 'fail'], async (mode) => {
    const events = await withIPC(page, 'get_active_journal_id', mode, async (control) => {
      const result = page.evaluate(() =>
        window.__TAURI_INTERNALS__.invoke('get_active_journal_id').then(
          () => true,
          () => false,
        ),
      );
      await control.wait();
      await control.release();
      requireCheck((await result) === (mode !== 'fail'), 'IPC outcome');
    });
    return { mode, events };
  });
}
async function run(page, choice, verify, size) {
  const invoke = (cmd, args = {}) =>
    page.evaluate(([cmd, args]) => window.__TAURI_INTERNALS__.invoke(cmd, args), [cmd, args]);
  // CDP can be reachable while the frontend is still restoring its startup session.
  await page
    .locator(
      '[data-testid="create-journal-button"],[data-testid="unlock-journal-button"],[data-testid="title-input"],[data-testid="timeline-toggle-button"]',
    )
    .first()
    .waitFor({ state: 'attached', timeout: 30000 });

  if (choice === 'ipc') return ipcChecks(page);
  const journals = () => invoke('list_journals');
  const active = await invoke('get_active_journal_id');
  const initial = (await journals()).find((j) => j.id === active);
  requireCheck(initial && resolve(initial.path) === dataDir, 'initial journal');
  const checkPath = async (filename) => {
    const path = resolve(dataDir, filename);
    guard(path);
    requireCheck((await invoke('get_diary_path')) === path, 'database path');
  };
  await checkPath(initial.db_filename);
  if (await invoke('is_diary_unlocked')) {
    // Drain the real editor before driving commands without the UI.
    await page.evaluate(async () => {
      const auth = await import(new URL('src/state/auth.ts', location.origin).href);
      await auth.lockJournal();
    });

    requireCheck(!(await invoke('is_diary_unlocked')), 'editor did not lock');
  }
  const context = { invoke, journals, checkPath, verify, size };
  const results = await inOrder(choice === 'all' ? presets : [choice], (preset) =>
    exercisePreset(preset, context),
  );
  await page.reload({ waitUntil: 'domcontentloaded' });
  return results.flat();
}
async function exercisePreset(preset, context) {
  const suffixes = preset === 'pair' ? ['A', 'B'] : ['A'];
  const results = await inOrder(suffixes, (suffix) => exerciseJournal(preset, suffix, context));
  if (preset === 'pair') requireCheck(results[0].id === results[1].id, 'matching IDs');
  return results.map((r) => r.summary);
}
async function exerciseJournal(preset, suffix, { invoke, journals, checkPath, verify, size }) {
  const label = 'Fixture-' + preset + '-' + suffix;
  const filename = label + '.db';
  guard(resolve(dataDir, filename));
  const existing = (await journals()).find((j) => j.db_filename === filename);
  requireCheck(verify ? existing?.name === label : !existing, 'fixture already exists or missing');
  const journal =
    existing ?? (await invoke('add_journal', { name: label, path: dataDir, dbFilename: filename }));
  await invoke('switch_journal', { id: journal.id });
  await checkPath(filename);
  const expected = verify ? 'present' : 'absent';
  requireCheck((await invoke('journal_file_state')) === expected, 'unexpected journal file state');
  if (!verify) {
    await invoke('create_diary_auto');
    try {
      await checkPath(filename);
      await seed(preset, label, size, invoke, await invoke('editor_session'));
    } finally {
      await invoke('lock_diary');
    }
  }
  await checkPath(filename);
  await invoke('unlock_diary_auto');
  try {
    await checkPath(filename);
    const { id, count } = await verifyRows(preset, label, size, invoke);
    return { id, summary: { preset, suffix, count } };
  } finally {
    await invoke('lock_diary');
  }
}
async function verifyRows(preset, label, size, invoke) {
  const session = await invoke('editor_session');
  const rows = await invoke('get_entries_for_date', { session, date });
  const count = { empty: 0, multi: 2, shared: 2, large: size }[preset] ?? 1;
  requireCheck(rows.length === count, 'row count');
  if (preset === 'pair') {
    requireCheck(rows[0].title === label, 'journal marker');
  }
  if (preset === 'shared') {
    const images = (await invoke('list_journal_image_summaries')).items;
    requireCheck(images.length === 1 && images[0].usage_count === 2, 'image sharing');
  }
  if (preset === 'attachment')
    requireCheck(
      !rows[0].title &&
        !rows[0].text &&
        (await invoke('list_entry_attachments', { entryId: rows[0].id })).length === 1,
      'attachment',
    );
  if (preset === 'snapshot')
    requireCheck(
      rows[0].title === label && (await invoke('list_backups')).length > 0,
      'restored snapshot',
    );
  if (preset === 'large')
    requireCheck(
      (await invoke('search_entries', { session, query: '東京' })).totalMatches === size,
      'mixed-language count',
    );
  return { id: rows[0]?.id, count };
}
async function seed(preset, label, size, invoke, session) {
  const add = async (title, text) => {
    const entry = await invoke('create_entry', { session, date });
    if (title || text)
      await invoke('save_entry', { session, id: entry.id, title, text, metadata: null });
    return entry.id;
  };
  switch (preset) {
    case 'empty':
      break;
    case 'pair':
      await add(label, '<p>marker</p>');
      break;
    case 'multi':
      await add('first', '');
      await add('second', '');
      break;
    case 'shared': {
      const html =
        '<p>shared</p><img src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=">';
      await add('first', html);
      await add('second', html);
      break;
    }
    case 'attachment': {
      const path = resolve(dir, randomUUID() + '.txt');
      writeFileSync(path, 'synthetic fixture', { flag: 'wx' });
      try {
        await invoke('add_entry_attachment', { entryId: await add('', ''), path });
      } finally {
        unlinkSync(path);
      }
      break;
    }
    case 'snapshot': {
      const id = await add(label, '<p>snapshot</p>');
      const snapshot = await invoke('create_backup_now');
      await invoke('save_entry', { session, id, title: 'changed', text: '', metadata: null });
      await invoke('restore_backup', { fileName: snapshot.file_name });
      break;
    }
    case 'large': {
      const text = '<p>東京 café needle ' + 'sample '.repeat(280) + '</p>';
      await inOrder(
        Array.from({ length: size }, (_, i) => i),
        (n) => add('row ' + n, text),
      );
      break;
    }
  }
}
async function main() {
  const args = process.argv.slice(2).filter((x) => x !== '--');
  const [choice, action = 'seed', rows = '1000'] = args;
  if (
    ![...presets, 'all', 'ipc'].includes(choice) ||
    !['seed', 'verify'].includes(action) ||
    args.length > 3
  )
    throw new Error('usage');
  const size = Number(rows);
  requireCheck(Number.isInteger(size) && size > 0 && size <= 10000, 'size');
  const release = await claim();
  try {
    const s = readState();
    requireCheck(s?.mode === 'sandbox', 'sandbox required');
    validateSandbox();
    const info = await inspect(s);
    requireCheck(info.running, 'not ready');
    const browser = await chromium.connectOverCDP('http://127.0.0.1:' + s.port, { timeout: 5000 });
    try {
      const pages = browser
        .contexts()
        .flatMap((c) => c.pages())
        .filter((p) => p.url() === info.page_url);
      requireCheck(pages.length === 1, 'page mismatch');
      const result = await run(pages[0], choice, action === 'verify', size);
      console.log(JSON.stringify({ choice, action, result }));
    } finally {
      await browser.close();
    }
  } finally {
    release();
  }
}
try {
  await main();
} catch (e) {
  // IPC errors can contain paths and content. Export only known categories.
  const allowed = [
    'usage',
    'size',
    'sandbox required',
    'not ready',
    'page mismatch',
    'initial journal',
    'editor did not lock',
    'database path',
    'fixture already exists or missing',
    'unexpected existing database',
    'row count',
    'journal marker',
    'image sharing',
    'attachment',
    'restored snapshot',
    'mixed-language count',
    'matching IDs',
    'IPC outcome',
  ];
  console.error(
    JSON.stringify({ error: allowed.includes(e?.message) ? e.message : 'fixture command failed' }),
  );
  process.exitCode = 1;
}
