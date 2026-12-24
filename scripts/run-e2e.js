#!/usr/bin/env node
import { spawnSync } from 'child_process';
import { fileURLToPath } from 'url';

const validModes = new Set(['clean', 'stateful']);
const modeArg = process.argv[2] ?? 'clean';
const passthroughArgs = process.argv.slice(3).filter((arg) => arg !== '--visible');
const isVisible = process.argv.includes('--visible') || process.env.E2E_VISIBLE === '1';

if (!validModes.has(modeArg)) {
  console.error(`Invalid E2E mode: "${modeArg}". Use "clean" or "stateful".`);
  process.exit(1);
}

if (process.platform === 'darwin') {
  console.error(
    '[e2e] The E2E suite cannot run on macOS: tauri-driver supports only Windows and Linux.\n' +
      '[e2e] Use Windows, Linux or CI. See e2e/CLAUDE.md.',
  );
  process.exit(1);
}

const IS_WIN = process.platform === 'win32';

// On Windows, "wdio" resolves to a .cmd shim; spawnSync can't exec that directly
// (CreateProcess has no PATHEXT resolution) so it fails with ENOENT even though
// `bun run test:e2e` works from a shell. Routing through cmd.exe /c fixes this the
// same way scripts/render-diagrams.mjs and scripts/check-diff-coverage.mjs do.
const wdioCommand = IS_WIN ? 'cmd.exe' : 'wdio';
const wdioArgs = IS_WIN
  ? ['/d', '/s', '/c', 'wdio', 'run', 'wdio.conf.ts', ...passthroughArgs]
  : ['run', 'wdio.conf.ts', ...passthroughArgs];

const env = { ...process.env, E2E_MODE: modeArg, ...(isVisible ? { E2E_VISIBLE: '1' } : {}) };
let command = wdioCommand;
let args = wdioArgs;

// On Windows the app window would open on top of the user's work and take the keyboard focus, and
// the user's typing could then reach the test. Run the suite on a separate, invisible desktop.
if (IS_WIN && !isVisible) {
  const quote = (arg) => (/[\s"]/.test(arg) ? `"${arg.replaceAll('"', '\\"')}"` : arg);
  env.E2E_COMMAND_LINE = [wdioCommand, ...wdioArgs].map(quote).join(' ');
  // Windows PowerShell cannot load the PowerShell 7 modules that an inherited path points to.
  for (const key of Object.keys(env)) {
    if (key.toLowerCase() === 'psmodulepath') delete env[key];
  }
  command = 'powershell.exe';
  const script = fileURLToPath(new URL('./e2e-hidden-desktop.ps1', import.meta.url));
  args = ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', script];
  console.log('[e2e] The suite runs on a hidden desktop. Use --visible to see the window.');
}

const result = spawnSync(command, args, { stdio: 'inherit', env });

process.exit(result.status ?? 1);
