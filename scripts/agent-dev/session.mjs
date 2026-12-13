import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { resolve, win32 } from 'node:path';
import {
  existsSync,
  readFileSync,
  writeFileSync,
  realpathSync,
  lstatSync,
  renameSync,
  mkdirSync,
} from 'node:fs';
import { randomUUID } from 'node:crypto';
import { root, tools } from './doctor.mjs';

export const dir = resolve(root, '.agent-dev');
export const statePath = resolve(dir, 'state.json');
export const sandbox = resolve(dir, 'sandbox');
export const appDir = resolve(sandbox, 'app');
export const dataDir = resolve(sandbox, 'data');
export const profile = resolve(sandbox, 'webview');
export const cli = resolve(root, tools.tauri);
export const config = (id) => resolve(dir, id + '.json');
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export function guard(path) {
  if (
    lstatSync(path, { throwIfNoEntry: false })?.isSymbolicLink() ||
    (existsSync(path) && realpathSync.native(path) !== path)
  )
    throw Error('refusing redirected path');
}
export function guardRoots() {
  for (const path of [dir, sandbox, appDir, dataDir, profile, statePath]) guard(path);
}
export function atomic(path, data) {
  const temp = path + '.' + randomUUID() + '.tmp';
  writeFileSync(temp, JSON.stringify(data), { flag: 'wx' });
  renameSync(temp, path);
}
export function readState() {
  guardRoots();
  if (!existsSync(statePath)) return null;
  const s = JSON.parse(readFileSync(statePath, 'utf8'));
  if (
    s.root !== root ||
    !validId(s.id) ||
    !['sandbox', 'real'].includes(s.mode) ||
    ![s.port, s.vite].every(validPort) ||
    s.port === s.vite ||
    !Number.isInteger(s.pid) ||
    s.pid < 0
  )
    throw Error('invalid or legacy state; inspect ownership manually');
  return s;
}
export const validId = (id) =>
  typeof id === 'string' && /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/.test(id);
// Kernel lifetime avoids abandoned lock files when a launcher is interrupted.
export function lease(name) {
  const key = createHash('sha256').update(name).digest('hex').slice(0, 32);
  const endpoint =
    process.platform === 'win32'
      ? '\\\\.\\pipe\\fenmark-' + key
      : resolve(tmpdir(), 'fenmark-' + key + '.sock');
  const server = createServer((socket) => socket.destroy());
  return new Promise((ok, fail) => {
    server.once('error', fail);
    server.listen(endpoint, () => ok(() => server.close()));
  });
}
export async function claim() {
  guardRoots();
  mkdirSync(dir, { recursive: true });
  return lease(root.toLowerCase());
}
export async function reserve(start, explicit, taken, releases) {
  let port = selectPort(start, taken, explicit);
  for (;;) {
    try {
      const release = await lease('port-' + port);
      releases.push(release);
      if (!listeners().some((l) => l.port === port)) return port;
    } catch (e) {
      if (e.code !== 'EADDRINUSE') throw e;
    }
    taken.add(port);
    port = selectPort(port, taken, explicit);
  }
}
const validPort = (p) => Number.isInteger(p) && p > 0 && p <= 65535;
export function selectPort(p, taken, explicit = false) {
  if (!validPort(p)) throw Error('invalid port');
  if (explicit && taken.has(p)) throw Error('port occupied');
  while (taken.has(p)) p++;
  if (!validPort(p)) throw Error('ports exhausted');
  return p;
}
// Never search the checkout or PATH for process-management utilities.
export function system32(...parts) {
  const windows = process.env.SystemRoot;
  if (!windows || !/^[a-z]:\\/i.test(windows)) throw new Error('invalid Windows directory');
  return win32.join(windows, 'System32', ...parts);
}
export function listeners() {
  // The remote port of a listening TCP socket is zero, independent of OS locale.
  const p = spawnSync(system32('netstat.exe'), ['-ano'], {
    encoding: 'utf8',
    windowsHide: true,
    timeout: 5000,
  });
  if (p.status !== 0) throw Error('listener discovery failed');
  return parseListeners(p.stdout);
}
export function parseListeners(text) {
  return text.split(/\r?\n/).flatMap((line) => {
    const m = line.match(/^\s*TCP\s+(\S+):(\d+)\s+\S+:0\s+\S+\s+(\d+)\s*$/);
    return m
      ? [{ local: ['127.0.0.1', '[::1]'].includes(m[1]), port: Number(m[2]), pid: Number(m[3]) }]
      : [];
  });
}
export function inventory(s) {
  const ports = listeners().filter((l) => l.port === s.port || l.port === s.vite);
  // Only retrieve command lines for the launcher and its listener processes.
  const ids = [s.pid, ...ports.map((l) => l.pid)];
  const script = readFileSync(new URL('./processes.ps1', import.meta.url), 'utf8');
  const powershell = system32('WindowsPowerShell', 'v1.0', 'powershell.exe');
  const p = spawnSync(powershell, ['-NoProfile', '-NonInteractive', '-Command', script], {
    encoding: 'utf8',
    windowsHide: true,
    timeout: 10000,
    env: { ...process.env, FENMARK_PIDS: ids.join(',') },
  });
  if (p.status !== 0) throw Error('process discovery failed');
  return { ports, processes: JSON.parse(p.stdout) };
}
export function verifyOwner(
  s,
  { processes, ports },
  policy = {
    config: config(s.id),
    cli,
    app: resolve(root, 'target/debug/mini-diarium.exe'),
    profile,
  },
) {
  const byPid = new Map(processes.map((p) => [p.pid, p]));
  const leader = s.pid ? byPid.get(s.pid) : null;
  if (!leader)
    return ports.length || processes.some((p) => p.exe === policy.app) ? 'foreign' : 'stale';
  if (
    leader.born !== s.born ||
    leader.exe !== process.execPath ||
    !leader.command?.includes(policy.cli) ||
    !leader.command.includes(policy.config)
  )
    return 'foreign';
  for (const l of ports) {
    let current = byPid.get(l.pid);
    if (!l.local || !current) return 'foreign';
    if (l.port === s.port && s.mode === 'sandbox') {
      const command = current.command ?? '';
      if (
        !command.includes('--user-data-dir="' + policy.profile + '\\EBWebView"') &&
        !command.includes('--user-data-dir=' + policy.profile + '\\EBWebView ')
      )
        return 'foreign';
    }
    const seen = new Set();
    let app = false;
    while (current && current !== leader && !seen.has(current.pid)) {
      seen.add(current.pid);
      if (current.exe === policy.app) app = true;
      const parent = byPid.get(current.parent);
      if (parent && parent.born > current.born) return 'foreign';
      current = parent;
    }
    if (current !== leader || (l.port === s.port && !app)) return 'foreign';
  }
  return [s.port, s.vite].every((port) => ports.some((l) => l.port === port))
    ? 'ready'
    : 'starting';
}
export const phaseFor = (text) =>
  /Running .*mini-diarium\.exe/.test(text)
    ? 'webview'
    : /Compiling|Building|Finished .*profile/.test(text)
      ? 'building'
      : 'starting';
// WebView2 exposes local CDP without TLS. Only accept canonical page endpoints
// on the verified session port, without credentials, redirects or extra paths.
function localPageEndpoint(value, port) {
  if (typeof value !== 'string' || !URL.canParse(value)) return false;
  const url = new URL(value);
  return (
    url.href === value &&
    url.protocol === 'ws:' &&
    ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname) &&
    url.port === String(port) &&
    !url.username &&
    !url.password &&
    !url.search &&
    !url.hash &&
    /^\/devtools\/page\/[\w-]+$/.test(url.pathname)
  );
}
export function matchingPage(pages, s) {
  return pages.find(
    (p) =>
      p.type === 'page' &&
      p.url === 'http://localhost:' + s.vite + '/' &&
      localPageEndpoint(p.webSocketDebuggerUrl, s.port),
  );
}
export async function pageFor(s) {
  if (!Number.isInteger(s.port) || s.port < 1 || s.port > 65535) return null;
  for (const base of ['http://127.0.0.1/json/list', 'http://[::1]/json/list']) {
    try {
      const endpoint = new URL(base);
      endpoint.port = String(s.port);
      const response = await fetch(endpoint, {
        signal: AbortSignal.timeout(1500),
        redirect: 'error',
      });
      if (response.ok) {
        const page = matchingPage(await response.json(), s);
        if (page) return page;
      }
    } catch {
      /* WebView2 can listen on either loopback address. */
    }
  }
  return null;
}
