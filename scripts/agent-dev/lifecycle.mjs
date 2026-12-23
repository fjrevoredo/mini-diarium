import { recordStop, resources } from './resources.mjs';
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  readFileSync,
  openSync,
  closeSync,
  readSync,
  fstatSync,
  rmSync,
  unlinkSync,
} from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { root, missingTools } from './doctor.mjs';
import {
  appDir,
  dataDir,
  profile,
  sandbox,
  dir,
  guard,
  guardRoots,
  atomic,
  claim,
  cli,
  config,
  inventory,
  listeners,
  pageFor,
  system32,
  phaseFor,
  readState,
  reserve,
  statePath,
  verifyOwner,
  wait,
} from './session.mjs';

// The app generates 16 hexadecimal digits, and a selected backup folder refuses other IDs.
const journalId = 'a9e27de05a9e27de';
const marker = resolve(sandbox, 'owner.json');
const journalConfig = resolve(appDir, 'config.json');
const log = resolve(dir, 'dev.log');
export function validateSandbox() {
  guardRoots();
  for (const path of [marker, journalConfig]) guard(path);
  if (!existsSync(marker) || JSON.parse(readFileSync(marker, 'utf8')).root !== root)
    throw new Error('unowned sandbox');
  const c = JSON.parse(readFileSync(journalConfig, 'utf8'));
  if (
    !c.journals?.length ||
    c.journals.some((j) => resolve(j.path) !== dataDir || /[\\/:]/.test(j.db_filename ?? ''))
  )
    throw new Error('foreign journal path');
}
function prepare() {
  if (existsSync(sandbox)) return validateSandbox();
  for (const path of [dataDir, appDir, profile]) mkdirSync(path, { recursive: true });
  atomic(marker, { root });
  atomic(journalConfig, {
    journals: [{ id: journalId, name: 'Agent Dev Journal', path: dataDir }],
    active_journal_id: journalId,
  });
}
function phase() {
  const fd = openSync(log, 'r');
  try {
    const buf = Buffer.alloc(4096);
    const length = readSync(fd, buf, 0, buf.length, Math.max(0, fstatSync(fd).size - buf.length));
    return phaseFor(buf.toString('utf8', 0, length));
  } finally {
    closeSync(fd);
  }
}
function currentPhase(page, owner, phase) {
  if (page) return 'ready';
  if (owner === 'ready') return 'waiting-for-page';
  if (owner !== 'starting') return owner;
  return phase === 'ready' ? 'disconnected' : phase;
}
export async function inspect(s) {
  if (!s) return { running: false, phase: 'absent' };
  if (s.pid === 0) return { running: false, phase: s.phase, id: s.id, reason: s.reason };
  const owner = verifyOwner(s, inventory(s));
  const page = owner === 'ready' ? await pageFor(s) : null;
  const current = currentPhase(page, owner, s.phase);
  return {
    running: !!page,
    phase: current,
    id: s.id,
    pid: s.pid,
    born: s.born,
    mode: s.mode,
    port: s.port,
    vite: s.vite,
    page_url: page?.url,
    reason: s.reason,
  };
}
async function start(opts, releases) {
  if (readState()) throw new Error('existing state; check status and stop first');
  if (missingTools().length) throw new Error('missing local tools; run agent:doctor');
  const timeout = Number(opts.timeout ?? 360);
  if (!Number.isFinite(timeout) || timeout <= 0) throw new Error('invalid timeout');
  const used = new Set(listeners().map((l) => l.port));
  const port = await reserve(Number(opts.port ?? 9222), opts.port !== undefined, used, releases);
  used.add(port);
  const vite = await reserve(Number(opts.vite ?? 1420), opts.vite !== undefined, used, releases);
  const id = randomUUID();
  const mode = opts['use-real-config'] ? 'real' : 'sandbox';
  if (mode === 'sandbox') prepare();
  atomic(config(id), {
    build: {
      devUrl: 'http://localhost:' + vite,
      beforeDevCommand:
        'node node_modules/vite/bin/vite.js --host localhost --strictPort --port ' + vite,
    },
  });
  guard(log);
  const s = { root, id, mode, port, vite, pid: 0, started: Date.now(), phase: 'starting' };
  atomic(statePath, s);
  try {
    s.pid = launch(s);
    atomic(statePath, s);
    s.born = inventory(s).processes.find((p) => p.pid === s.pid)?.born;
    if (!s.born) throw new Error('launcher exited');
    atomic(statePath, s);
    return await waitForReady(s, s.started + timeout * 1000);
  } catch (e) {
    s.reason = ['launcher exited', 'unverified endpoint', 'startup deadline exceeded'].includes(
      e.message,
    )
      ? e.message
      : 'launch failed';
    s.phase = 'failed';
    atomic(statePath, s);
    throw new Error(s.reason);
  }
}
function launch({ port, mode, id }) {
  const env = {
    ...process.env,
    CARGO_TARGET_DIR: resolve(root, 'target'),
    MINI_DIARIUM_FONTS_DIR: resolve(root, 'fonts'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      '--remote-debugging-address=127.0.0.1 --remote-debugging-port=' + port,
  };
  // Vite HMR shares the selected HTTP server. Preserve normal journal selection on restart.
  for (const k of [
    'TAURI_DEV_HOST',
    'MINI_DIARIUM_DATA_DIR',
    'MINI_DIARIUM_APP_DIR',
    'MINI_DIARIUM_WEBVIEW_DATA_DIR',
    'WEBVIEW2_USER_DATA_FOLDER',
  ])
    delete env[k];
  if (mode === 'sandbox')
    Object.assign(env, { MINI_DIARIUM_APP_DIR: appDir, MINI_DIARIUM_WEBVIEW_DATA_DIR: profile });

  const script = readFileSync(new URL('./launch.ps1', import.meta.url), 'utf8');
  const result = spawnSync(
    system32('WindowsPowerShell', 'v1.0', 'powershell.exe'),
    ['-NoProfile', '-NonInteractive', '-Command', script],
    {
      cwd: root,
      windowsHide: true,
      encoding: 'utf8',
      timeout: 15000,
      env: {
        ...env,
        FENMARK_NODE: process.execPath,
        FENMARK_CLI: cli,
        FENMARK_CONFIG: config(id),
        FENMARK_ID: id,
      },
    },
  );
  const pid = Number(result.stdout);
  if (result.status !== 0 || !Number.isSafeInteger(pid) || pid <= 0)
    throw new Error('launch failed');
  return pid;
}
async function waitForReady(s, deadline) {
  if (Date.now() >= deadline) throw new Error('startup deadline exceeded');
  try {
    process.kill(s.pid, 0);
  } catch {
    throw new Error('launcher exited');
  }
  const next = existsSync(log) ? phase() : 'starting';
  if (next !== s.phase) {
    s.phase = next;
    atomic(statePath, s);
  }
  const bound = listeners();
  if ([s.port, s.vite].every((port) => bound.some((l) => l.port === port))) {
    const result = await inspect(s);
    if (result.running) {
      s.readyMs = Date.now() - s.started;
      s.phase = 'ready';
      atomic(statePath, s);
      return result;
    }
    if (result.phase === 'foreign') throw new Error('unverified endpoint');
  }
  await wait(600);
  return waitForReady(s, deadline);
}
async function waitForStop(s, remaining) {
  if (!remaining || !listeners().some((l) => [s.port, s.vite].includes(l.port))) return;
  await wait(250);
  return waitForStop(s, remaining - 1);
}
async function stop(keep) {
  const s = readState();
  if (!s) return { phase: 'absent' };
  const owner = verifyOwner(s, inventory(s));
  if (owner === 'foreign') throw new Error('unverified ownership');
  if (owner !== 'stale') {
    const result = spawnSync(system32('taskkill.exe'), ['/F', '/T', '/PID', String(s.pid)], {
      windowsHide: true,
      timeout: 15000,
    });
    if (result.status !== 0) throw new Error('termination failed');
  }
  await waitForStop(s, 30);
  if (verifyOwner(s, inventory(s)) !== 'stale') throw new Error('shutdown incomplete');
  if (!keep && s.mode === 'sandbox' && existsSync(sandbox)) {
    validateSandbox();
    rmSync(sandbox, { recursive: true, maxRetries: 5, retryDelay: 200 });
  }
  recordStop(s);
  rmSync(config(s.id), { force: true });
  unlinkSync(statePath);
  return { phase: 'stopped', id: s.id, kept: keep };
}
async function main() {
  const [command, ...args] = process.argv.slice(2);
  const options = { help: { type: 'boolean', short: 'h' } };
  if (command === 'start')
    Object.assign(options, {
      port: { type: 'string' },
      vite: { type: 'string' },
      timeout: { type: 'string' },
      'use-real-config': { type: 'boolean' },
    });
  if (command === 'cleanup')
    Object.assign(options, { days: { type: 'string' }, apply: { type: 'boolean' } });
  if (command === 'stop') options['keep-sandbox'] = { type: 'boolean' };
  const { values } = parseArgs({ args: args.filter((x) => x !== '--'), options });
  if (values.help)
    return {
      usage:
        'start [--port N] [--vite N] [--timeout seconds] [--use-real-config] | status | probe | cleanup [--days N] [--apply] | stop [--keep-sandbox]',
    };
  if (process.platform !== 'win32') throw new Error('Windows only');
  if (command === 'probe' || command === 'status') {
    const result = await inspect(readState());
    if (command === 'probe' && !result.running) process.exitCode = 1;
    return result;
  }
  const releases = [await claim()];
  try {
    if (command === 'cleanup') {
      const s = readState();
      const { phase } = await inspect(s);
      return resources(s, phase, values);
    }
    if (command === 'start') return await start(values, releases);
    if (command === 'stop') return await stop(values['keep-sandbox'] ?? false);
    throw new Error('unknown command');
  } finally {
    for (const release of releases) release();
  }
}
if (process.argv[1] === import.meta.filename) {
  try {
    console.log(JSON.stringify(await main()));
  } catch (e) {
    let reason = e.message;
    if (e.code === 'EADDRINUSE') reason = 'operation in progress';
    else if (e.code || e instanceof SyntaxError)
      reason = 'invalid arguments, state or filesystem error';
    console.error(JSON.stringify({ running: false, phase: 'error', reason }));
    process.exitCode = 1;
  }
}
