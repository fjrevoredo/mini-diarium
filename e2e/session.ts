/**
 * One isolated app environment for each WebdriverIO worker (one worker runs one spec file).
 *
 * A worker owns its `tauri-driver`, its ports, its journal, its app config and its WebView
 * profile. On Linux it also owns its X display. Nothing is shared, so spec files can run at the
 * same time and in any order, and a failure in one file cannot change the result of another.
 */

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { createServer, type AddressInfo, type Server } from 'node:net';
import { join } from 'node:path';

// The app generates 16 hexadecimal digits, and a selected backup folder refuses an ID with a hyphen.
const JOURNAL_ID = 'e2e57a7ef0e2e57a';
const START_ATTEMPTS = 3;
const START_TIMEOUT_MS = 20000;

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

/** Ask the OS for free ports. All are held at the same time, so they are different. */
async function freePorts(count: number): Promise<number[]> {
  const servers = await Promise.all(
    Array.from(
      { length: count },
      () =>
        new Promise<Server>((resolve, reject) => {
          const server = createServer();
          server.once('error', reject);
          server.listen(0, '127.0.0.1', () => resolve(server));
        }),
    ),
  );
  const ports = servers.map((server) => (server.address() as AddressInfo).port);
  await Promise.all(servers.map((server) => new Promise((resolve) => server.close(resolve))));
  return ports;
}

function killTree(child: ChildProcess): void {
  if (child.exitCode !== null || child.signalCode !== null || child.pid === undefined) return;
  // On Windows, tauri-driver does not stop msedgedriver when it is killed.
  if (process.platform === 'win32') {
    // An absolute path, so a folder in PATH cannot supply another program (SonarCloud S4036).
    const taskkill = `${process.env['SystemRoot'] ?? 'C:\\Windows'}\\System32\\taskkill.exe`;
    spawnSync(taskkill, ['/T', '/F', '/PID', String(child.pid)], { stdio: 'ignore' });
  } else {
    child.kill();
  }
}

/**
 * Start a private X display and return its name. Two app windows on one display without a window
 * manager would compete for the keyboard focus. Xvfb selects a free number and writes it to fd 3.
 */
function startDisplay(): Promise<{ name: string; process: ChildProcess }> {
  return new Promise((resolve, reject) => {
    const child = spawn(
      'Xvfb',
      ['-displayfd', '3', '-screen', '0', '1280x1024x24', '-nolisten', 'tcp'],
      { stdio: ['ignore', 'ignore', 'inherit', 'pipe'] },
    );
    child.once('error', (error) =>
      reject(new Error(`[e2e] Xvfb did not start. Install it, or use --visible. ${error.message}`)),
    );
    child.once('exit', (code) => reject(new Error(`[e2e] Xvfb stopped at startup (code ${code})`)));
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
  const deadline = Date.now() + START_TIMEOUT_MS;
  while (Date.now() < deadline) {
    if (startError) throw startError;
    if (driver.exitCode !== null) throw new Error(`tauri-driver stopped (code ${driver.exitCode})`);
    const ready = await fetch(`http://127.0.0.1:${port}/status`, {
      signal: AbortSignal.timeout(2000),
    })
      .then((response) => response.ok)
      .catch(() => false);
    // The answer can come from another program that took the port. Our driver then stops.
    if (ready && driver.exitCode === null) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`tauri-driver did not answer on port ${port} in ${START_TIMEOUT_MS} ms`);
}

export async function startAppSession(options: {
  root: string;
  nativeDriver?: string;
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
    // TAURI_DEV must not reach the app.
    const { TAURI_DEV: _drop, ...env } = process.env;
    if (process.platform === 'linux' && !options.visible) {
      const display = await startDisplay();
      children.push(display.process);
      env['DISPLAY'] = display.name;
      env['GDK_BACKEND'] = 'x11'; // GTK prefers Wayland, which would open on the user's desktop.
    }

    // Another process can take a port between the check and the start, so try again then.
    for (let attempt = 1; ; attempt++) {
      const [port, nativePort] = await freePorts(2);
      const driver = spawn(
        'tauri-driver',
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
