import { basename, join, resolve } from 'node:path';
import { availableParallelism, freemem, tmpdir } from 'node:os';
import { mkdtempSync, existsSync, readdirSync, mkdirSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { randomInt } from 'node:crypto';
import { SevereServiceError } from 'webdriverio';
import { PORT_BASE_MAX, PORT_BASE_MIN, startAppSession, type AppSession } from './e2e/session';

type E2eMode = 'clean' | 'stateful';
const e2eMode: E2eMode = process.env['E2E_MODE'] === 'stateful' ? 'stateful' : 'clean';
const statefulRoot = process.env['E2E_STATEFUL_ROOT'] ?? join(process.cwd(), '.e2e-stateful');
const isVisible = process.env['E2E_VISIBLE'] === '1';

// WebdriverIO loads this file in the launcher and again in each worker. The launcher sets these
// variables in onPrepare, and the workers inherit them.
const RUN_ROOT = 'E2E_RUN_ROOT';
const NATIVE_DRIVER = 'E2E_NATIVE_DRIVER';
const PORT_BASE = 'E2E_PORT_BASE';

const MAX_WORKERS = 12;

/** The number of spec files that run at the same time. `E2E_WORKERS` overrides the limits. */
function workerCount(): number {
  // Visible windows share one desktop and would take the focus from each other.
  if (isVisible) return 1;
  // Repeated runs of one spec file share its stateful journal, so they must run in sequence.
  if (e2eMode === 'stateful' && process.argv.some((arg) => arg.startsWith('--repeat'))) return 1;
  const requested = Number(process.env['E2E_WORKERS']);
  if (Number.isInteger(requested) && requested > 0) return requested;
  // One app with its WebView needs up to about 1 GB.
  const byMemory = Math.floor(freemem() / 1024 ** 3);
  // A worker waits for a part of its time. On 4 CPUs, 6 workers are 17% faster than 4, and 8 give
  // no more.
  const byCpu = Math.ceil(availableParallelism() * 1.5);
  return Math.max(1, Math.min(MAX_WORKERS, byCpu, byMemory));
}

// Resolve binary path to an absolute path — tauri-driver requires this on Windows
const appBinary = resolve(
  process.cwd(),
  process.platform === 'win32' ? 'target/release/mini-diarium.exe' : 'target/release/mini-diarium',
);

// Local cache for downloaded msedgedriver binaries
const driversDir = join(process.cwd(), '.drivers');

/**
 * Find the installed WebView2 runtime version on Windows.
 * tauri-driver drives the WebView2 runtime embedded in the Tauri window,
 * not the Edge browser itself — so msedgedriver must match the WebView2 version,
 * which can differ from the installed Edge browser version.
 */
function detectWebView2Version(): string | null {
  const x86 = process.env['PROGRAMFILES(X86)'] ?? 'C:\\Program Files (x86)';
  const local = process.env['LOCALAPPDATA'] ?? '';

  const candidates = [
    join(x86, 'Microsoft', 'EdgeWebView', 'Application'),
    join(local, 'Microsoft', 'EdgeWebView', 'Application'),
  ];

  for (const dir of candidates) {
    if (!existsSync(dir)) continue;
    try {
      const versions = readdirSync(dir)
        .filter((v) => /^\d+\.\d+/.test(v))
        .sort()
        .reverse();
      if (versions.length > 0) return versions[0];
    } catch {
      // ignore
    }
  }
  return null;
}

/**
 * Ensure a cached msedgedriver matching the given version exists in .drivers/.
 * Downloads from the Microsoft CDN using PowerShell if not already cached.
 * Returns the path to the cached binary.
 */
function ensureCachedDriver(version: string): string {
  mkdirSync(driversDir, { recursive: true });
  const driverPath = join(driversDir, `msedgedriver-${version}.exe`);

  if (existsSync(driverPath)) {
    console.log(`[wdio] Using cached msedgedriver ${version}`);
    return driverPath;
  }

  console.log(`[wdio] Downloading msedgedriver ${version} from Microsoft CDN...`);
  const url = `https://msedgedriver.microsoft.com/${version}/edgedriver_win64.zip`;
  const zipPath = join(driversDir, `msedgedriver-${version}.zip`);
  const extractDir = join(driversDir, `extract-${version}`);

  const ps = [
    `Invoke-WebRequest -Uri '${url}' -OutFile '${zipPath}'`,
    `Expand-Archive -Path '${zipPath}' -DestinationPath '${extractDir}' -Force`,
    `Move-Item -Force '${extractDir}\\msedgedriver.exe' '${driverPath}'`,
    `Remove-Item -Recurse -Force '${zipPath}', '${extractDir}'`,
  ].join('; ');

  const result = spawnSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', ps], {
    stdio: 'inherit',
  });

  if (result.error) throw result.error;
  if (result.status !== 0 || !existsSync(driverPath)) {
    throw new Error(
      `[wdio] Failed to download msedgedriver ${version}.\n` +
        `Download manually from: ${url}\n` +
        `Extract msedgedriver.exe and place it at: ${driverPath}`,
    );
  }

  console.log(`[wdio] Cached msedgedriver ${version} → ${driverPath}`);
  return driverPath;
}

/**
 * The path of the msedgedriver that matches the WebView2 runtime. Undefined on Linux, where
 * tauri-driver finds webkit2gtk-driver itself. macOS never gets here (see scripts/run-e2e.js).
 */
function nativeDriverPath(): string | undefined {
  if (process.platform !== 'win32') return undefined;

  const version = detectWebView2Version();
  if (!version) {
    console.warn(
      '[wdio] Could not detect WebView2 runtime version. ' +
        'tauri-driver will search PATH for msedgedriver.',
    );
    return undefined;
  }

  console.log(`[wdio] Detected WebView2 runtime version: ${version}`);
  return ensureCachedDriver(version);
}

// The folder that this launcher created. Only this one is deleted, never a path from the environment.
let createdRunRoot: string | undefined;

// The app environment of this worker.
let appSession: AppSession | undefined;

// wdio v9 config type. `WebdriverIO.Config` (not the v8 `Options.Testrunner`)
// is what carries `capabilities` — it extends `Options.Testrunner` plus
// `Capabilities.WithRequestedTestrunnerCapabilities`, which adds that field.
export const config: WebdriverIO.Config = {
  specs: ['./e2e/specs/**/*.spec.ts'],
  maxInstances: workerCount(),

  capabilities: [
    {
      // Windows uses WebView2 (Edge-based) → msedgedriver expects 'edge'.
      // Linux uses WebKitGTK → WebKitWebDriver (webkit2gtk-driver) does not
      // recognise 'edge', and an empty string '' is also rejected (treated as
      // a non-matching value, not as "omit"). Spreading nothing omits the key
      // from the JSON entirely, which satisfies WebKitWebDriver's W3C
      // capability matching ("no browserName constraint" == match any).
      ...(process.platform === 'win32' ? { browserName: 'edge' } : {}),
      // Disable WebDriver BiDi — wdio v9 enables it by default but it conflicts
      // with Tauri's custom tauri://localhost URI scheme. Classic WebDriver
      // protocol is what tauri-driver was designed for.
      'wdio:enforceWebDriverClassic': true,
      // @ts-expect-error — tauri:options is not in the standard WebDriver types
      'tauri:options': {
        application: appBinary,
      },
    },
  ],

  // e2e/session.ts starts one X display for each worker.
  displayServerEnabled: false,

  logLevel: 'info',
  bail: 0,
  baseUrl: 'http://localhost',
  waitforTimeout: 10000,
  // A session normally starts in about 2 s. On Linux, WebKitWebDriver selects a free port for the
  // app, and another process can take it first. The app then never connects, and only a new
  // session helps, so do not wait the default 120 s for it.
  connectionRetryTimeout: 30000,
  connectionRetryCount: 3,

  // beforeSession sets the port, because each worker has its own tauri-driver.
  hostname: '127.0.0.1',
  path: '/',

  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: {
    ui: 'bdd',
    timeout: 60000,
  },

  // Runs in the launcher, before the workers start.
  onPrepare: () => {
    try {
      console.log(`[wdio] E2E mode: ${e2eMode}, up to ${config.maxInstances} spec files at a time`);
      const driver = nativeDriverPath();
      // The environment of the caller must not select the driver.
      if (driver) process.env[NATIVE_DRIVER] = driver;
      else delete process.env[NATIVE_DRIVER];
      process.env[PORT_BASE] = String(randomInt(PORT_BASE_MIN, PORT_BASE_MAX));
      if (e2eMode === 'clean') createdRunRoot = mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-'));
      process.env[RUN_ROOT] = createdRunRoot ?? statefulRoot;
    } catch (error) {
      // WDIO logs ordinary onPrepare errors and still starts workers.
      throw new SevereServiceError(error instanceof Error ? error.message : String(error));
    }
  },

  // Runs in the worker, before it connects. WebdriverIO reads `config` and `capabilities` after
  // this hook, so the changes here apply to the session.
  //
  // Do NOT add browser.setWindowSize() to any hook. lib.rs (MINI_DIARIUM_E2E=1) sets the size
  // before win.show(), so the WebView renders at 800×660 from its first paint. A later resize
  // leaves stale CSS viewport values and brings back the white gap at the top.
  beforeSession: async (config, capabilities, specs, cid) => {
    // The stateful lane finds the journal of a spec file by the name of the file. In the clean lane,
    // `--repeat` can run one file in two workers at the same time.
    const specName = basename(specs[0], '.spec.ts');
    try {
      appSession = await startAppSession({
        root: join(process.env[RUN_ROOT]!, e2eMode === 'clean' ? `${specName}-${cid}` : specName),
        nativeDriver: process.env[NATIVE_DRIVER],
        portBase: Number(process.env[PORT_BASE]),
        worker: Number(cid.split('-')[1]),
        visible: isVisible,
      });
    } catch (error) {
      // WDIO only logs a hook error and then connects without this environment. Stop the worker,
      // which makes the spec file fail.
      console.error(`[e2e] Could not start the app environment of ${specName}:`, error);
      process.exit(1);
    }
    (config as WebdriverIO.Config).port = appSession.port;
    if (process.platform === 'win32') {
      const caps = capabilities as { 'tauri:options': Record<string, unknown> };
      caps['tauri:options']['webviewOptions'] = { userDataFolder: appSession.webviewDir };
    }
  },

  afterSession: () => {
    appSession?.stop();
  },

  // Runs in the launcher after all workers have finished.
  onComplete: () => {
    if (!createdRunRoot) return;
    try {
      rmSync(createdRunRoot, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch (error) {
      console.warn(`[wdio] Failed to remove temp dir ${createdRunRoot}:`, error);
    }
  },
};
