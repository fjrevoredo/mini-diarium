import { recordStop, resources } from './resources.mjs';
import { spawn, spawnSync } from 'node:child_process';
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

const marker = resolve(sandbox, 'owner.json');
const journalConfig = resolve(appDir, 'config.json');
const log = resolve(dir, 'dev.log');
export function validateSandbox() {
  guardRoots();
  for (const path of [marker, journalConfig]) guard(path);
  if (!existsSync(marker) || JSON.parse(readFileSync(marker, 'utf8')).root !== root)
    throw Error('unowned sandbox');
  const c = JSON.parse(readFileSync(journalConfig, 'utf8'));
  if (
    !c.journals?.length ||
    c.journals.some((j) => resolve(j.path) !== dataDir || /[\\/:]/.test(j.db_filename ?? ''))
  )
    throw Error('foreign journal path');
}
function prepare() {
  if (existsSync(sandbox)) return validateSandbox();
  for (const path of [dataDir, appDir, profile]) mkdirSync(path, { recursive: true });
  atomic(marker, { root });
  atomic(journalConfig, {
    journals: [{ id: 'agent-dev', name: 'Agent Dev Journal', path: dataDir }],
    active_journal_id: 'agent-dev',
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
export async function inspect(s) {
  if (!s) return { running: false, phase: 'absent' };
  if (s.pid === 0) return { running: false, phase: s.phase, id: s.id, reason: s.reason };
  const owner = verifyOwner(s, inventory(s));
  const page = owner === 'ready' ? await pageFor(s) : null;
  const current = page
    ? 'ready'
    : owner === 'ready'
      ? 'waiting-for-page'
      : owner === 'starting'
        ? s.phase === 'ready'
          ? 'disconnected'
          : s.phase
        : owner;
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
  if (readState()) throw Error('existing state; check status and stop first');
  if (missingTools().length) throw Error('missing local tools; run agent:doctor');
  const timeout = Number(opts.timeout ?? 360);
  if (!Number.isFinite(timeout) || timeout <= 0) throw Error('invalid timeout');
  const used = new Set(listeners().map((l) => l.port));
  const port = await reserve(Number(opts.port ?? 9222), opts.port !== undefined, used, releases);
  used.add(port);
  const vite = await reserve(Number(opts.vite ?? 1420), opts.vite !== undefined, used, releases);
  const id = randomUUID();
  const mode = opts['use-real-config'] ? 'real' : 'sandbox';
  if (mode === 'sandbox') prepare();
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
  const fd = openSync(log, 'w');
  try {
    const child = spawn(process.execPath, [cli, 'dev', '--config', config(id)], {
      cwd: root,
      env,
      detached: true,
      windowsHide: true,
      stdio: ['ignore', fd, fd],
    });
    await new Promise((ok, fail) => child.once('spawn', ok).once('error', fail));
    child.unref();
    s.pid = child.pid;
    atomic(statePath, s);
    const processes = inventory(s).processes;
    s.born = processes.find((p) => p.pid === s.pid)?.born;
    if (!s.born) throw Error('launcher exited');
    atomic(statePath, s);
    while (Date.now() - s.started < timeout * 1000) {
      const next = phase();
      if (next !== s.phase) {
        s.phase = next;
        atomic(statePath, s);
      }
      if (child.exitCode !== null) throw Error('launcher exited');
      const bound = listeners();
      if ([port, vite].every((p) => bound.some((l) => l.port === p))) {
        const result = await inspect(s);
        if (result.running) {
          s.readyMs = Date.now() - s.started;
          s.phase = 'ready';
          atomic(statePath, s);
          return result;
        }
        if (result.phase === 'foreign') throw Error('unverified endpoint');
      }
      await wait(600);
    }
    throw Error('startup deadline exceeded');
  } catch (e) {
    s.reason = ['launcher exited', 'unverified endpoint', 'startup deadline exceeded'].includes(
      e.message,
    )
      ? e.message
      : 'launch failed';
    s.phase = 'failed';
    atomic(statePath, s);
    throw Error(s.reason);
  } finally {
    closeSync(fd);
  }
}
async function stop(keep) {
  const s = readState();
  if (!s) return { phase: 'absent' };
  const owner = verifyOwner(s, inventory(s));
  if (owner === 'foreign') throw Error('unverified ownership');
  if (owner !== 'stale') {
    const result = spawnSync(system32('taskkill.exe'), ['/F', '/T', '/PID', String(s.pid)], {
      windowsHide: true,
      timeout: 15000,
    });
    if (result.status !== 0) throw Error('termination failed');
  }
  for (let i = 0; i < 30 && listeners().some((l) => [s.port, s.vite].includes(l.port)); i++)
    await wait(250);
  if (verifyOwner(s, inventory(s)) !== 'stale') throw Error('shutdown incomplete');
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
  if (process.platform !== 'win32') throw Error('Windows only');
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
    throw Error('unknown command');
  } finally {
    for (const release of releases) release();
  }
}
if (process.argv[1] === import.meta.filename) {
  try {
    console.log(JSON.stringify(await main()));
  } catch (e) {
    const reason =
      e.code === 'EADDRINUSE'
        ? 'operation in progress'
        : e.code || e instanceof SyntaxError
          ? 'invalid arguments, state or filesystem error'
          : e.message;
    console.error(JSON.stringify({ running: false, phase: 'error', reason }));
    process.exitCode = 1;
  }
}
