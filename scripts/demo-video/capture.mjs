// Seeds a synthetic journal in a fresh agent-dev sandbox and captures every app state
// that compose.html uses. See README.md.
import { chromium } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inspect, validateSandbox } from '../agent-dev/lifecycle.mjs';
import { claim, dataDir, readState } from '../agent-dev/session.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const work = resolve(process.env.DEMO_WORK ?? resolve(here, '../../.agent-dev/demo-video'));
const cap = resolve(work, 'cap');
const PASSWORD = 'correct horse battery';
const TITLE = "Can't sleep";
const LINE_1 = "I haven't told anyone this yet.";
const LINE_2 = "In March I'm quitting my job to open the bakery.";
const ENTRIES = [
  ['02-08', 'Bread, finally', '<p>Third loaf this month, and the first one I would serve to a guest. Dad ate half of it standing at the counter.</p>'],
  ['02-21', 'Snow day', '<p>Everything closed. Made soup, read for five hours, answered nobody.</p>'],
  ['03-21', 'The empty shop on Linden Street', '<p>The corner shop is for rent. I stood at the window longer than I would like to admit. It would make a good bakery.</p>'],
  ['04-11', "Dinner at Sam's", '<p>Too much wine, the good kind of too much. Walked home along the tram line and sang.</p>'],
  ['05-03', 'Just numbers', '<p>Worked out what a small bakery costs to run. Scary. Not impossible.</p>'],
  ['06-14', 'First swim of the year', '<p>Freezing. Went back in twice.</p>'],
  ['07-19', 'Lisbon, day two', '<p>Got lost on purpose. Ended up in a tiny bakery where nobody was in a hurry. I want to feel like that room.</p>'],
  ['08-30', 'We sorted it out', '<p>Long talk with Sam. I said sorry first. It was not as hard as I had made it.</p>'],
  ['09-12', "4 a.m. at Rosa's", '<p>Rosa let me work a shift at her bakery. Flour in my hair, feet gone. I have not been this happy in years.</p>'],
  ['10-10', "Grandma's recipe book", '<p>Found it behind the atlas. Her handwriting gets bigger when she likes something.</p>'],
  ['10-31', 'What it could look like', '<p>Drew the bakery tonight instead of sleeping.</p>{sketch}'],
  ['11-15', 'Quiet Sunday', '<p>No plans, no phone. Rain on the window all afternoon.</p>'],
  ['12-05', 'Sam asked what I keep writing', '<p>I said "lists".</p>'],
  ['12-13', 'I called about the lease', '<p>They asked what the bakery would be called. I panicked and hung up.</p>'],
];
const SKETCH_TITLE = 'What it could look like';

const id = (name) => `[data-testid=${name}]`;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const pad = (n, width) => String(n).padStart(width, '0');

const state = readState();
if (state?.mode !== 'sandbox') throw new Error('start an agent-dev sandbox first');
// A stale state file can name a port that another app uses now, with a real journal.
const release = await claim();
validateSandbox();
const info = await inspect(state);
if (!info.running) throw new Error(`the sandbox is not ready: ${info.phase}`);
mkdirSync(cap, { recursive: true });

const edge = await chromium.launch({ channel: 'msedge' });
const paper = await edge.newPage({ viewport: { width: 1200, height: 800 }, deviceScaleFactor: 1.5 });
await paper.goto(pathToFileURL(resolve(here, 'sketch.html')).href);
const sketch = await paper.screenshot({ type: 'jpeg', quality: 88 });
await edge.close();

const browser = await chromium.connectOverCDP(`http://127.0.0.1:${state.port}`);
try {
  const context = browser.contexts()[0];
  const page = context.pages().find((p) => p.url() === info.page_url);
  if (!page) throw new Error('the sandbox page was not found');
  page.setDefaultTimeout(8000);
  const cdp = await context.newCDPSession(page);
  // Three times the size, so the camera in compose.html can move in without blur.
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 3, mobile: false });
  await cdp.send('Emulation.setScrollbarsHidden', { hidden: true });

  const invoke = (cmd, args = {}) =>
    page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  const shot = async (name) => {
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 93 });
    writeFileSync(resolve(cap, name + '.jpg'), Buffer.from(data, 'base64'));
  };
  // compose.html draws its own caret and transitions.
  const freeze = () => page.addStyleTag({ content: '*{caret-color:transparent!important;transition:none!important}' });
  const park = () => page.mouse.move(2, 700);
  const caret = () =>
    page.evaluate(() => {
      const range = getSelection().getRangeAt(0);
      const node = range.startContainer;
      const box = range.getClientRects()[0] ?? (node.nodeType === 1 ? node : node.parentElement).getBoundingClientRect();
      return [box.x, box.y, box.height];
    });

  // Seed
  if (resolve(await invoke('get_diary_path')) !== resolve(dataDir, 'diary.db')) throw new Error('not the sandbox journal');
  await invoke('rename_journal', { id: await invoke('get_active_journal_id'), name: 'Personal' });
  await page.evaluate(() => {
    localStorage.setItem('theme-preference', 'dark');
    localStorage.setItem('preferences', JSON.stringify({ firstDayOfWeek: 1, enableSpellcheck: false, editorFontSize: 18 }));
  });
  // The first load of a cold dev server is slow.
  await page.reload({ timeout: 60000 });
  // The sandbox starts with a journal entry in the config but without a journal file.
  await page.click(id('journal-missing-create-button'), { timeout: 60000 });
  await page.fill(id('password-create-input'), PASSWORD);
  await page.fill(id('password-repeat-input'), PASSWORD);
  await page.click(id('create-journal-button'));
  const tour = page.locator(id('onboarding-next-btn'));
  await tour.waitFor();
  while (await tour.count()) {
    await tour.click();
    await sleep(150);
  }
  const session = await invoke('editor_session');
  const image = `<img src="data:image/jpeg;base64,${sketch.toString('base64')}">`;
  for (const [day, title, text] of ENTRIES) {
    const { id: entry } = await invoke('create_entry', { session, date: `${new Date().getFullYear()}-${day}` });
    await invoke('save_entry', { session, id: entry, title, text: text.replace('{sketch}', image), metadata: null });
  }
  await page.locator('button:has(.lucide-bell)').first().click();
  await page.getByText('Mark all read').click();
  await page.keyboard.press('Escape');
  await sleep(500);
  // A new unlock loads the seeded days into the calendar.
  await page.click(id('lock-journal-button'));
  await page.fill(id('password-unlock-input'), PASSWORD);
  await page.click(id('unlock-journal-button'));
  await page.waitForSelector(id('title-input'));
  await freeze();
  await sleep(1500);

  // Write
  const meta = { title: TITLE, L1: LINE_1, L2: LINE_2, pwN: PASSWORD.length };
  await park();
  await page.fill(id('title-input'), TITLE);
  await page.click('.ProseMirror');
  await sleep(450);
  meta.carets = [await caret()];
  await shot('t000');
  let n = 0;
  for (const ch of `${LINE_1}\n${LINE_2}`) {
    if (ch === '\n') await page.keyboard.press('Enter');
    else await page.keyboard.type(ch);
    await sleep(25);
    meta.carets.push(await caret());
    await shot('t' + pad(++n, 3));
  }
  meta.glyphs = await page.evaluate(() => {
    const o = [];
    for (const { firstChild: node } of document.querySelectorAll('.ProseMirror p'))
      for (let i = 0; i < node.length; i++) {
        const range = document.createRange();
        range.setStart(node, i);
        range.setEnd(node, i + 1);
        const box = range.getBoundingClientRect();
        o.push([node.data[i], box.x, box.y, box.width, box.height]);
      }
    return { o };
  });
  await sleep(1800);

  // Lock, then read the bytes that are on disk
  await page.click(id('lock-journal-button'));
  await page.waitForSelector(id('password-unlock-input'));
  await sleep(500);
  const db = resolve(cap, 'diary.db');
  if (existsSync(resolve(dataDir, 'diary.db-wal'))) throw new Error('the journal is not fully written');
  copyFileSync(resolve(dataDir, 'diary.db'), db);
  const bytes = readFileSync(db);
  // The video claims "0 matches", so the capture must prove it.
  for (const word of ['bakery', 'March', 'quitting', 'anyone', 'Linden', 'sleep'])
    for (const encoding of ['utf8', 'utf16le'])
      if (bytes.includes(Buffer.from(word, encoding))) throw new Error('plaintext in the journal file');
  const sqlite = new DatabaseSync(db, { readOnly: true });
  const text = Buffer.from(sqlite.prepare('SELECT text_encrypted AS t FROM entries ORDER BY id DESC LIMIT 1').get().t);
  sqlite.close();
  const off = bytes.indexOf(text);
  if (off < 0) throw new Error('encrypted entry not found in the file');
  const start = Math.max(0, Math.min((off & ~15) - 32, (bytes.length - 16 * 14) & ~15));
  writeFileSync(
    resolve(cap, 'cipher.json'),
    JSON.stringify({ off, len: text.length, start, size: bytes.length, hex: bytes.subarray(start, start + 16 * 14).toString('hex') }),
  );

  // Unlock
  await freeze();
  await page.click(id('password-unlock-input'));
  await sleep(200);
  await shot('pw00');
  n = 0;
  for (const ch of PASSWORD) {
    await page.keyboard.type(ch);
    await sleep(20);
    await shot('pw' + pad(++n, 2));
  }
  await page.keyboard.press('Enter');
  await page.waitForSelector(id('title-input'));
  await park();
  await sleep(1800);
  await shot('back');

  // Search
  await page.click(id('search-button'));
  await park();
  await sleep(600);
  await shot('s0');
  n = 0;
  for (const ch of 'bakery') {
    await page.keyboard.type(ch);
    await sleep(700);
    await shot('s' + ++n);
  }
  const hit = page.locator(id('search-overlay')).getByText(SKETCH_TITLE).first();
  await hit.hover();
  await sleep(200);
  await shot('shover');
  await hit.click();
  await sleep(1500);
  await page.locator('.ProseMirror p').first().click();
  await park();
  await sleep(500);
  await shot('sketch');

  writeFileSync(resolve(cap, 'meta.json'), JSON.stringify(meta));
  console.log(`captured to ${cap}`);
} finally {
  await browser.close();
  release();
}
