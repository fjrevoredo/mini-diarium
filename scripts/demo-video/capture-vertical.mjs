// Captures the app in a narrow window for the vertical search and export videos.
// Run it after capture.mjs, in the same sandbox: it uses the journal that capture.mjs made.
import { chromium } from '@playwright/test';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inspect, validateSandbox } from '../agent-dev/lifecycle.mjs';
import { claim, dataDir, readState } from '../agent-dev/session.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const work = resolve(process.env.DEMO_WORK ?? resolve(here, '../../.agent-dev/demo-video'));
const cap = resolve(work, 'cap-vertical');
const EXPORT = resolve(cap, 'my-diary.md');
const WIDTH = 400;
const FIRST_TITLE = 'The empty shop on Linden Street';

const id = (name) => `[data-testid=${name}]`;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

const state = readState();
if (state?.mode !== 'sandbox') throw new Error('start an agent-dev sandbox first');
const release = await claim();
validateSandbox();
const info = await inspect(state);
if (!info.running) throw new Error(`the sandbox is not ready: ${info.phase}`);
rmSync(cap, { recursive: true, force: true });
mkdirSync(cap, { recursive: true });

const browser = await chromium.connectOverCDP(`http://127.0.0.1:${state.port}`);
try {
  const context = browser.contexts()[0];
  const page = context.pages().find((p) => p.url() === info.page_url);
  if (!page) throw new Error('the sandbox page was not found');
  page.setDefaultTimeout(8000);
  const cdp = await context.newCDPSession(page);
  const size = (height) =>
    cdp.send('Emulation.setDeviceMetricsOverride', { width: WIDTH, height, deviceScaleFactor: 4, mobile: false });
  await cdp.send('Emulation.setScrollbarsHidden', { hidden: true });
  const invoke = (cmd, args = {}) =>
    page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  const meta = {};
  const box = (selector) => page.locator(selector).first().evaluate((e) => {
    const { x, y, width, height } = e.getBoundingClientRect();
    return [x, y, width, height];
  });
  const shot = async (name) => {
    // The header is wider than this window, so a focused field can move the page to the side.
    await page.evaluate(() => { for (const e of document.querySelectorAll('*')) if (e.scrollLeft) e.scrollLeft = 0; });
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 93 });
    writeFileSync(resolve(cap, name + '.jpg'), Buffer.from(data, 'base64'));
  };
  const park = () => page.mouse.move(2, 2);

  if (resolve(await invoke('get_diary_path')) !== resolve(dataDir, 'diary.db')) throw new Error('not the sandbox journal');
  // The largest font size of the app and short dates, so the text is readable on a phone.
  await page.evaluate(() => {
    const preferences = JSON.parse(localStorage.getItem('preferences'));
    localStorage.setItem('preferences', JSON.stringify({ ...preferences, editorFontSize: 24, timelineDateFormat: 'medium' }));
  });
  await size(850);
  await page.reload({ timeout: 60000 });
  await page.locator(`${id('title-input')}, ${id('password-unlock-input')}`).first().waitFor({ timeout: 60000 });
  if (await page.locator(id('password-unlock-input')).count()) {
    await page.fill(id('password-unlock-input'), 'correct horse battery');
    await page.click(id('unlock-journal-button'));
    await page.waitForSelector(id('title-input'));
  }
  await page.addStyleTag({ content: '*{caret-color:transparent!important;transition:none!important}' });
  await sleep(1800);
  await park();
  await shot('today');

  // The timeline is taller than the window, so the edit can move over the whole year.
  await page.click(id('timeline-toggle-button'));
  await size(1300);
  await park();
  await sleep(800);
  await shot('timeline');
  await size(850);

  // Export: the native save dialog cannot be captured, so this answers it with a path.
  await page.click(id('header-more-menu-trigger'));
  await page.click(id('header-more-menu-export-item'));
  await page.waitForSelector(id('export-overlay'));
  await sleep(600);
  await page.selectOption('#export-format', { label: 'Markdown' });
  await page.evaluate(() => document.activeElement.blur());
  await park();
  await sleep(300);
  meta.exportDialog = await box(id('export-overlay'));
  await shot('export');
  await page.evaluate((path) => {
    const original = window.fetch;
    window.fetch = async (input, init) => {
      if (!decodeURIComponent(String(input?.url ?? input)).endsWith('/plugin:dialog|save')) return original.call(window, input, init);
      window.fetch = original;
      return new Response(JSON.stringify(path), { headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' } });
    };
  }, EXPORT);
  const start = page.getByRole('button', { name: 'Start Export' });
  meta.exportButton = await start.evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
  await start.click();
  await page.getByText('Export Successful!').waitFor();
  await park();
  await sleep(300);
  meta.doneDialog = await box(id('export-overlay'));
  await shot('exported');
  await page.click(id('export-cancel-button'));
  await page.click(id('timeline-toggle-button'));
  await page.waitForSelector(id('title-input'));

  // Search: a tall window shows all results.
  await size(1700);
  await page.click(id('search-button'));
  await park();
  await sleep(600);
  await shot('s0');
  let n = 0;
  for (const ch of 'bakery') {
    await page.keyboard.type(ch);
    await sleep(700);
    await shot('s' + ++n);
  }
  meta.search = await box(id('search-overlay'));
  meta.list = await box(`${id('search-overlay')} .overflow-y-auto`);
  const hits = page.locator(`${id('search-overlay')} .overflow-y-auto button`);
  meta.hits = await hits.evaluateAll((all) => all.map((e) => {
    const { x, y, width, height } = e.getBoundingClientRect();
    return { box: [x, y, width, height], text: e.innerText };
  }));
  const last = hits.last();
  if (!(await last.innerText()).startsWith(FIRST_TITLE)) throw new Error('the oldest result is not the first bakery entry');
  await last.hover();
  await sleep(200);
  await shot('shover');
  await last.click();
  await size(850);
  await sleep(1500);
  await park();
  await shot('first');
  meta.lines = await page.evaluate(() => {
    const p = document.querySelector('.ProseMirror p');
    const node = p.firstChild;
    const from = node.data.indexOf('I stood');
    const range = document.createRange();
    range.setStart(node, from);
    range.setEnd(node, node.data.indexOf('admit.') + 6);
    return [...range.getClientRects()].map((r) => [r.x, r.y, r.width, r.height]);
  });

  writeFileSync(resolve(cap, 'meta.json'), JSON.stringify(meta));
  const text = readFileSync(EXPORT, 'utf8');
  for (const title of [FIRST_TITLE, "Can't sleep"]) if (!text.includes(title)) throw new Error(`the export has no entry "${title}"`);
  console.log(`captured to ${cap}`);
} finally {
  await browser.close();
  release();
}
