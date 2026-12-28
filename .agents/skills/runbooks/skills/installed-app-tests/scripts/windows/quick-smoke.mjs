#!/usr/bin/env node
/**
 * Quick release smoke test for Windows installed app.
 *
 * Prerequisites:
 *   1. Unpack the MSI without installing:
 *        msiexec /a <file.msi> /qn TARGETDIR=<abs-dir>
 *      (If another installer blocks Windows Installer with exit code 1618,
 *       unpack the MSI with 7-Zip instead; the binary is inside as `Path`.)
 *   2. Start the app with an isolated profile:
 *        $id = ./start.ps1 -Exe <exe> -Profile <test-dir>\p1 -Port 9333
 *   3. Run this script:
 *        node quick-smoke.mjs 9333 <out-dir>
 */
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { connect, sleep, testId } from './app.mjs';

const port = Number(process.argv[2] ?? '9333');
const outDir = process.argv[3] ?? '.';
const password = process.env.FENMARK_PW ?? 'throwaway-Pass-1';
const runId = `win-smoke-${Date.now()}`;

await mkdir(outDir, { recursive: true });
const app = await connect(port);

try {
  // Create the pre-registered journal (no native save dialog required).
  await app.click(testId('create-journal-here-button'));
  await app.fill(testId('password-create-input'), password);
  await app.fill(testId('password-repeat-input'), password);
  await app.click(testId('password-create-submit'));
  await app.visible(testId('lock-button'));

  // Dismiss the first-run tour if shown so it does not intercept header clicks.
  await sleep(600);
  const hasTour = await app.run(() => {
    const btn = [...document.querySelectorAll('button')].find((b) =>
      /skip|done|minimize tour/i.test(b.textContent ?? ''),
    );
    if (btn) {
      btn.click();
      return true;
    }
    return false;
  });
  if (hasTour) await sleep(400);

  // Type an entry and wait for autosave.
  await app.click('.ProseMirror');
  await app.type(`Windows quick smoke entry ${runId}`);
  await sleep(1200);

  // Lock and unlock to verify encryption round-trip and persistence.
  await app.click(testId('lock-button'));
  await app.visible(testId('password-unlock-input'));
  await app.fill(testId('password-unlock-input'), password);
  await app.click(testId('password-unlock-submit'));
  await app.visible(testId('lock-button'));
  await sleep(2000); // Wait for unlock animation to settle before screenshot.

  const text = await app.run(() => document.querySelector('.ProseMirror')?.textContent ?? '');
  if (!text.includes(runId)) {
    throw new Error(`Entry text did not survive lock/unlock: ${JSON.stringify(text)}`);
  }

  const shotPath = join(outDir, `${runId}.png`);
  await app.screenshot(shotPath);
  console.log(`windows quick-smoke: PASS (${runId}, screenshot=${shotPath})`);
} finally {
  app.close();
}
