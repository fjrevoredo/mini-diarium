/**
 * One isolated app environment for each WebdriverIO worker (one worker runs one spec file).
 *
 * A worker owns its `tauri-driver`, its ports, its journal, its app config and its WebView
 * profile. On Linux it also owns its X display. Nothing is shared, so spec files can run at the
 * same time and in any order, and a failure in one file cannot change the result of another.
 */

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { homedir } from 'node:os';
import { join } from 'node:path';

// The app generates 16 hexadecimal digits, and a selected backup folder refuses an ID with a hyphen.
const JOURNAL_ID = 'e2e57a7ef0e2e57a';
const START_ATTEMPTS = 3;
const START_TIMEOUT_MS = 20000;

/** The first port of a run is between these two. Linux gives out ports from 32768, Windows from 49152. */
export const PORT_BASE_MIN = 10000;
export const PORT_BASE_MAX = 27000;

export interface AppSession {
  port: number;
  webviewDir: string;
  stop: () => void;
}

/** Create the folders of one spec file. A `config.json` that exists is kept (stateful lane). */
function prepareFolders(root: string) {
  const dirs = { data: join(root, 'data'), app: join(root, 'app'), webview: join(root, 'webview') };
  for (const dir of Object.values(dirs)) mkdirSync(dir, { recursive: true });
  // The app must show exactly one journal and must not read the developer's own config.json.
  const configPath = join(dirs.app, 'config.json');
  if (!existsSync(configPath)) {
    writeFileSync(
      configPath,
      JSON.stringify({
        journals: [{ id: JOURNAL_ID, name: 'E2E Journal', path: dirs.data }],
        active_journal_id: JOURNAL_ID,
      }),
    );
  }
  return dirs;
}

/** Whether this process can listen on the port. */
function isFree(port: number): Promise<boolean> {
  return new Promise((resolve) => {
    const server = createServer();
    server.once('error', () => resolve(false));
    server.listen(port, '127.0.0.1', () => server.close(() => resolve(true)));
  });
}

/**
 * Return the ports of tauri-driver and of its native driver.
 *
 * tauri-driver forwards to a port number and does not see if another driver answers there. So no
 * two workers of one run may use the same port: each worker has its own pair, counted from
 * `portBase`. The OS does not give these ports to other programs (`PORT_BASE_MAX`).
 */
async function portPair(portBase: number, worker: number): Promise<[number, number]> {
  for (let step = 0; step < 5; step++) {
    const port = portBase + 2 * worker + step * 1000;
    if ((await isFree(port)) && (await isFree(port + 1))) return [port, port + 1];
  }
  throw new Error(`[e2e] No free ports for worker ${worker} from port ${portBase}`);
}

/** The absolute path of the tauri-driver that `cargo install` made. */
function tauriDriverPath(): string {
  const cargoHome = process.env['CARGO_HOME'] ?? join(homedir(), '.cargo');
  const path = join(
    cargoHome,
    'bin',
    process.platform === 'win32' ? 'tauri-driver.exe' : 'tauri-driver',
  );
  if (!existsSync(path)) {
    throw new Error(`[e2e] ${path} does not exist. Install it: cargo install tauri-driver`);
  }
  return path;
}

function killTree(child: ChildProcess): void {
  if (child.exitCode !== null || child.signalCode !== null || child.pid === undefined) return;
  // On Windows, tauri-driver does not stop msedgedriver when it is killed.
  if (process.platform === 'win32') {
    // An absolute path, so a folder in PATH cannot supply another program (SonarCloud S4036).
    const taskkill = join(process.env['SystemRoot'] ?? 'C:/Windows', 'System32', 'taskkill.exe');
    spawnSync(taskkill, ['/T', '/F', '/PID', String(child.pid)], { stdio: 'ignore' });
  } else {
    child.kill();
  }
}

const XVFB = '/usr/bin/Xvfb';

/**
 * Start a private X display and return its name. Two app windows on one display without a window
 * manager would compete for the keyboard focus. Xvfb selects a free number and writes it to fd 3.
 */
function startDisplay(): Promise<{ name: string; process: ChildProcess }> {
  return new Promise((resolve, reject) => {
    const child = spawn(
      XVFB,
      ['-displayfd', '3', '-screen', '0', '1280x1024x24', '-nolisten', 'tcp'],
      { stdio: ['ignore', 'ignore', 'inherit', 'pipe'] },
    );
    child.once('error', (error) => {
      clearTimeout(timer);
      reject(new Error(`[e2e] Xvfb did not start. Install it, or use --visible. ${error.message}`));
    });
    child.once('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`[e2e] Xvfb stopped at startup (code ${code})`));
    });
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`[e2e] Xvfb did not answer in ${START_TIMEOUT_MS} ms`));
    }, START_TIMEOUT_MS);
    let output = '';
    child.stdio[3]?.on('data', (chunk: Buffer) => {
      output += chunk.toString();
      if (!output.includes('\n')) return;
      clearTimeout(timer);
      resolve({ name: `:${output.trim()}`, process: child });
    });
  });
}

/**
 * WebKitWebDriver selects a free port for the app, and another process can take it before the app
 * does. The app then runs, but no driver can reach it. Stop it, so that the next session attempt of
 * WebdriverIO does not start a second app on the same journal and display.
 */
function watchLostPort(driver: ChildProcess): void {
  let line = '';
  driver.stderr?.on('data', (chunk: Buffer) => {
    process.stderr.write(chunk);
    const lines = (line + chunk.toString()).split('\n');
    line = lines.pop() ?? '';
    for (const text of lines) {
      const pid = /:(\d+)\): .*Failed to start remote inspector server/.exec(text)?.[1];
      if (!pid) continue;
      try {
        process.kill(Number(pid));
      } catch {
        // The app has already ended.
      }
    }
  });
}

/** Wait until the native driver answers through tauri-driver. */
async function waitForDriver(driver: ChildProcess, port: number): Promise<void> {
  let startError: Error | undefined;
  driver.once('error', (error) => (startError = error));
  const stopped = () => driver.exitCode !== null || driver.signalCode !== null;
  const deadline = Date.now() + START_TIMEOUT_MS;
  while (Date.now() < deadline) {
    if (startError) throw startError;
    if (stopped()) {
      throw new Error(`tauri-driver stopped (${driver.exitCode ?? driver.signalCode})`);
    }
    const ready = await fetch(`http://127.0.0.1:${port}/status`, {
      signal: AbortSignal.timeout(2000),
    })
      .then((response) => response.ok)
      .catch(() => false);
    // The answer can come from another program that took the port. Our driver then stops.
    if (ready && !stopped()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`tauri-driver did not answer on port ${port} in ${START_TIMEOUT_MS} ms`);
}

export async function startAppSession(options: {
  root: string;
  nativeDriver?: string;
  portBase: number;
  /** The number of this worker, which selects its ports. */
  worker: number;
  visible: boolean;
}): Promise<AppSession> {
  const dirs = prepareFolders(options.root);
  const children: ChildProcess[] = [];
  const stop = () => {
    for (const child of children.splice(0).reverse()) killTree(child);
  };
  // The last chance to stop the processes, for example after a failed session start.
  process.once('exit', stop);

  try {
    // These must not reach the app: a dev server address, and one WebView profile for all workers.
    const env = { ...process.env };
    delete env['TAURI_DEV'];
    delete env['MINI_DIARIUM_WEBVIEW_DATA_DIR'];
    if (process.platform === 'linux' && !options.visible) {
      const display = await startDisplay();
      children.push(display.process);
      env['DISPLAY'] = display.name;
      env['GDK_BACKEND'] = 'x11'; // GTK prefers Wayland, which would open on the user's desktop.
      // Xvfb has no GPU, so WebKit would paint through an emulated one. That uses two busy threads for
      // each app, and several apps that start together then show no frame for 10 s or more.
      env['WEBKIT_SKIA_ENABLE_CPU_RENDERING'] = '1';
    }

    const driverPath = tauriDriverPath();
    // Another process can take a port between the check and the start, so try again then.
    for (let attempt = 1; ; attempt++) {
      const [port, nativePort] = await portPair(options.portBase, options.worker);
      const driver = spawn(
        driverPath,
        [
          '--port',
          String(port),
          '--native-port',
          String(nativePort),
          ...(options.nativeDriver ? ['--native-driver', options.nativeDriver] : []),
        ],
        {
          stdio: ['ignore', 'inherit', 'pipe'],
          env: {
            ...env,
            MINI_DIARIUM_DATA_DIR: dirs.data,
            MINI_DIARIUM_APP_DIR: dirs.app,
            // On Windows, msedgedriver must know the profile, so wdio.conf.ts sends it there.
            ...(process.platform === 'linux'
              ? { MINI_DIARIUM_WEBVIEW_DATA_DIR: dirs.webview }
              : {}),
            // The test viewport, and no saved window geometry.
            MINI_DIARIUM_E2E: '1',
          },
        },
      );
      children.push(driver);
      watchLostPort(driver);
      try {
        await waitForDriver(driver, port);
        return { port, webviewDir: dirs.webview, stop };
      } catch (error) {
        killTree(driver);
        if (attempt === START_ATTEMPTS) throw error;
        console.warn(`[e2e] Driver start ${attempt} failed, trying again: ${String(error)}`);
      }
    }
  } catch (error) {
    stop();
    throw error;
  }
}
