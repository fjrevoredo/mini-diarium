// Checks D1 on Windows: node lock-check.mjs <process id> [port] [screenshot folder]
// Needs a new profile from start.ps1. Creates a journal with invented text.
import { join } from 'node:path';
import { connect, osEvents, sleep, testId } from './app.mjs';

const [processId, port = '9333', shots] = process.argv.slice(2);
const password = 'throwaway-Pass-1';
const editor = '.ProseMirror';
const app = await connect(Number(port));
const os = await osEvents(processId);
let failed = 0;
const report = (name, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${detail}`);
};

await app.click(testId('journal-missing-create-button'));
await app.fill(testId('password-create-input'), password);
await app.fill(testId('password-repeat-input'), password);
await app.click(testId('create-journal-button'));
await app.visible(testId('title-input'));
await app.run(() => {
  for (let i = 0; i < 20; i++) document.querySelector('[data-testid=onboarding-next-btn]')?.click();
});

await os.send('control');
await sleep(2500);
report(
  'control event keeps the journal open',
  await app.run((s) => !!document.querySelector(s), editor),
);

for (const event of [...Array(10).fill('lock'), ...Array(3).fill('suspend')]) {
  const text = ` ${event}-${crypto.randomUUID()}`;
  await app.click(editor);
  await app.send('Input.dispatchKeyEvent', {
    type: 'keyDown',
    key: 'End',
    code: 'End',
    windowsVirtualKeyCode: 35,
    modifiers: 2,
  });
  const start = performance.now();
  await app.type(text);
  await os.send(event);
  const delay = Math.round(performance.now() - start);
  await app.visible(testId('password-unlock-input'));
  await app.fill(testId('password-unlock-input'), password);
  await app.click(testId('unlock-journal-button'));
  await app.visible(editor);
  const kept = await app
    .wait((s, t) => document.querySelector(s)?.innerText.includes(t), editor, text.trim())
    .catch(() => false);
  report(event, kept, `event ${delay} ms after the text`);
}
// The unlock animation blurs an earlier picture.
if (shots) await sleep(2000);
if (shots) await app.screenshot(join(shots, 'lock-check.png'));
os.close();
app.close();
process.exitCode = failed ? 1 : 0;
