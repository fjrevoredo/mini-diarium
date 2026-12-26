// Renders compose.html frame by frame. See README.md.
//   node scripts/demo-video/render.mjs stills 1,5,9     PNG stills for review
//   node scripts/demo-video/render.mjs video            master.mp4, poster.webp and the web files (1080p60)
//   node scripts/demo-video/render.mjs encode [master]  only web.av1.mp4 and web.mp4, from a master
//   node scripts/demo-video/render.mjs vertical-stills 1,5,9   stills of the 9:16 video
//   node scripts/demo-video/render.mjs vertical                vertical/vertical.mp4 with key sounds (1080x1920)
//   Add `search` or `export` at the end of a vertical command for these videos (vertical-search/, vertical-export/).
import { chromium } from '@playwright/test';
import { createServer } from 'node:http';
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync } from 'node:fs';
import { dirname, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeKeySounds } from './sound.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../..');
const work = resolve(process.env.DEMO_WORK ?? resolve(repo, '.agent-dev/demo-video'));
const FPS = 60;
const WORKERS = 5;
/** Second of the video that the website shows before playback. */
const POSTER = 7;
const [mode = 'video', list = ''] = process.argv.slice(2);
const vertical = mode.startsWith('vertical');
const story = vertical ? process.argv[mode.endsWith('stills') ? 4 : 3] : undefined;
if (story && !['search', 'export'].includes(story)) throw new Error(`unknown video: ${story}`);
const name916 = ['vertical', story].filter(Boolean).join('-');
const page916 = { html: `compose-${name916}.html`, viewport: { width: 1080, height: 1920 }, dir: resolve(work, name916) };
const page169 = { html: 'compose.html', viewport: { width: 1920, height: 1080 }, dir: work };
const { html, viewport, dir } = vertical ? page916 : page169;

function ffmpeg(...args) {
  const { status } = spawnSync('ffmpeg', ['-v', 'error', '-y', ...args], { stdio: 'inherit' }); // NOSONAR — developer-controlled PATH: known toolchain executable
  if (status !== 0) throw new Error('ffmpeg failed');
}
const color = ['-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709'];
function encodeWeb(master) {
  const web = ['-g', '300', '-pix_fmt', 'yuv420p', ...color, '-an', '-movflags', '+faststart'];
  ffmpeg('-i', master, '-c:v', 'libsvtav1', '-preset', '4', '-crf', '42', ...web, resolve(work, 'web.av1.mp4'));
  // Level 4.2 is the limit of many hardware decoders. Without it, veryslow selects 5.1.
  const h264 = ['-preset', 'veryslow', '-tune', 'animation', '-crf', '26', '-refs', '4', '-level', '4.2'];
  ffmpeg('-i', master, '-c:v', 'libx264', ...h264, ...web, resolve(work, 'web.mp4'));
}
if (mode === 'encode') {
  mkdirSync(work, { recursive: true });
  encodeWeb(resolve(list || resolve(work, 'master.mp4')));
  process.exit();
}

const types = { html: 'text/html', css: 'text/css', js: 'text/javascript', json: 'application/json', svg: 'image/svg+xml', jpg: 'image/jpeg' };
const roots = { '/work/': work, '/repo/': repo };
if (vertical && !story) {
  // The video shows "0 matches" for this word, so prove it for the file whose bytes are on screen.
  const db = readFileSync(resolve(work, 'cap/diary.db'));
  const { start, hex } = JSON.parse(readFileSync(resolve(work, 'cap/cipher.json'), 'utf8'));
  if (!db.subarray(start).toString('hex').startsWith(hex)) throw new Error('cipher.json is not from this diary.db');
  for (const encoding of ['utf8', 'utf16le'])
    if (db.includes(Buffer.from('bakery', encoding))) throw new Error('plaintext in the journal file');
}
const server = createServer((req, res) => {
  const url = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const prefix = Object.keys(roots).find((p) => url.startsWith(p));
  const file = prefix ? resolve(roots[prefix], url.slice(prefix.length)) : resolve(here, html);
  if (prefix && !file.startsWith(roots[prefix] + sep)) return res.writeHead(403).end();
  try {
    const body = readFileSync(file);
    res.writeHead(200, { 'content-type': types[file.split('.').pop()] ?? 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));

const browser = await chromium.launch({ channel: 'msedge' });
async function open() {
  const page = await browser.newPage({ viewport });
  page.on('pageerror', (e) => console.error(e));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitForFunction(() => window.ready);
  return page;
}
const frame = async (page, t, path) => {
  await page.evaluate((s) => window.seek(s), t);
  await page.screenshot({ path, ...(path.endsWith('.jpg') ? { type: 'jpeg', quality: 97 } : {}) });
};

try {
  if (mode.endsWith('stills')) {
    mkdirSync(resolve(dir, 'stills'), { recursive: true });
    const page = await open();
    for (const [i, t] of list.split(',').map(Number).entries())
      await frame(page, t, resolve(dir, 'stills', String(i).padStart(2, '0') + '.png'));
  } else {
    const frames = resolve(dir, 'frames');
    rmSync(frames, { recursive: true, force: true });
    mkdirSync(frames, { recursive: true });
    const first = await open();
    const total = Math.round((await first.evaluate(() => window.DURATION)) * FPS);
    let next = 0;
    const run = async (page) => {
      while (next < total) {
        const n = next++;
        await frame(page, n / FPS, resolve(frames, String(n).padStart(5, '0') + '.jpg'));
      }
    };
    const pages = [first, ...(await Promise.all(Array.from({ length: WORKERS - 1 }, open)))];
    await Promise.all(pages.map(run));
    // Fast scaling rounds the near-black background to a visible green tint.
    // The screenshots carry an ICC profile, which would replace the BT.709 tags in the file.
    const convert = 'sidedata=mode=delete:type=ICC_PROFILE,format=gbrp,scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709';
    const images = ['-framerate', String(FPS), '-i', resolve(frames, '%05d.jpg')];
    if (vertical) {
      const wav = resolve(dir, 'keys.wav');
      writeKeySounds(wav, resolve(work, 'keys'), total / FPS, await first.evaluate(() => window.KEYS));
      const h264 = ['-c:v', 'libx264', '-preset', 'slow', '-crf', '16', '-level', '4.2', ...color];
      // At 192k, the AAC encoder of one ffmpeg build (2026-09-30) never ends on the long silent parts.
      const aac = ['-c:a', 'aac', '-b:a', '128k', '-movflags', '+faststart'];
      ffmpeg(...images, '-i', wav, '-vf', convert, ...h264, ...aac, resolve(dir, `${name916}.mp4`));
    } else {
      const master = resolve(work, 'master.mp4');
      ffmpeg(...images, '-vf', convert, '-c:v', 'libx264', '-crf', '12', ...color, master);
      encodeWeb(master);
      ffmpeg('-i', resolve(frames, String(POSTER * FPS).padStart(5, '0') + '.jpg'), '-c:v', 'libwebp', '-q:v', '86', resolve(work, 'poster.webp'));
    }
    console.log(`${total} frames -> ${dir}`);
  }
} finally {
  await browser.close();
  server.close();
}
