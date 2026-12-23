import { join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { mkdtempSync, existsSync, readdirSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { SevereServiceError } from 'webdriverio';

type E2eMode = 'clean' | 'stateful';
const e2eMode: E2eMode = process.env['E2E_MODE'] === 'stateful' ? 'stateful' : 'clean';
const isCleanMode = e2eMode === 'clean';
// The app generates 16 hexadecimal digits, and a selected backup folder refuses an ID with a hyphen.
const statefulJournalId = 'e2e57a7ef0e2e57a';
const statefulRoot = process.env['E2E_STATEFUL_ROOT'] ?? join(process.cwd(), '.e2e-stateful');

// temp dirs for clean-room E2E isolation
const testDataDir = isCleanMode ? mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-data-')) : null;
const testAppDir = isCleanMode ? mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-app-')) : null;
const testWebviewDir =
  isCleanMode && process.platform === 'win32'
    ? mkdtempSync(join(tmpdir(), 'mini-diarium-e2e-webview-'))
    : null;
const statefulDataDir = !isCleanMode ? join(statefulRoot, 'data') : null;
const statefulAppDir = !isCleanMode ? join(statefulRoot, 'app') : null;
const statefulWebviewDir =
  !isCleanMode && process.platform === 'win32' ? join(statefulRoot, 'webview') : null;
const diaryDataDir = isCleanMode ? testDataDir : statefulDataDir;
const appConfigDir = isCleanMode ? testAppDir : statefulAppDir;
const webviewUserDataDir = isCleanMode ? testWebviewDir : statefulWebviewDir;

// tauri-driver process handle
let tauriDriver: ChildProcess | undefined;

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
 * Returns the --native-driver args for tauri-driver on Windows.
 * Detects the WebView2 runtime version and supplies a matching msedgedriver.
 * On Linux returns []: tauri-driver uses webkit2gtk-driver. macOS never gets here, because
 * tauri-driver does not support it (see scripts/run-e2e.js).
 */
function nativeDriverArgs(): string[] {
  if (process.platform !== 'win32') return [];

  const version = detectWebView2Version();
  if (!version) {
    console.warn(
      '[wdio] Could not detect WebView2 runtime version. ' +
        'tauri-driver will search PATH for msedgedriver.',
    );
    return [];
  }

  console.log(`[wdio] Detected WebView2 runtime version: ${version}`);
  const driverPath = ensureCachedDriver(version);
  return ['--native-driver', driverPath];
}

function removeTempDir(path: string | null): void {
  if (!path) return;
  try {
    rmSync(path, { recursive: true, force: true });
  } catch (error) {
    console.warn(`[wdio] Failed to remove temp dir ${path}:`, error);
  }
}

function waitForDriverStartup(driver: ChildProcess): Promise<void> {
  return new Promise((resolve, reject) => {
    function cleanup() {
      clearTimeout(timer);
      driver.off('error', onError);
      driver.off('exit', onExit);
    }

    function onError(error: Error) {
      cleanup();
      reject(error);
    }

    function onExit(code: number | null, signal: NodeJS.Signals | null) {
      onError(
        new Error('[wdio] tauri-driver exited during startup (' + (signal ?? 'code ' + code) + ')'),
      );
    }

    // Give tauri-driver time to bind before the workers connect.
    const timer = setTimeout(() => {
      cleanup();
      resolve();
    }, 3000);
    driver.once('error', onError);
    driver.once('exit', onExit);
  });
}

// wdio v9 config type. `WebdriverIO.Config` (not the v8 `Options.Testrunner`)
// is what carries `capabilities` — it extends `Options.Testrunner` plus
// `Capabilities.WithRequestedTestrunnerCapabilities`, which adds that field.
export const config: WebdriverIO.Config = {
  specs: ['./e2e/specs/**/*.spec.ts'],
  maxInstances: 1,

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
        ...(process.platform === 'win32' && webviewUserDataDir
          ? {
              webviewOptions: {
                userDataFolder: webviewUserDataDir,
              },
            }
          : {}),
      },
    },
  ],

  logLevel: 'info',
  bail: 0,
  baseUrl: 'http://localhost',
  waitforTimeout: 10000,
  connectionRetryTimeout: 120000,
  connectionRetryCount: 3,

  // Connect to tauri-driver (default port 4444)
  hostname: '127.0.0.1',
  port: 4444,
  path: '/',

  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: {
    ui: 'bdd',
    timeout: 60000,
  },

  before: async () => {
    if (!isCleanMode) return;

    // Window size is set by lib.rs (MINI_DIARIUM_E2E=1) before win.show(), so the
    // WebView renders at 800×660 from its very first paint.
    // Do NOT add browser.setWindowSize() here. WebDriver setWindowRect fires after
    // first paint and uses different size semantics than Tauri's LogicalSize —
    // a post-render resize leaves CSS viewport values stale and re-introduces the
    // white-gap-at-top bug. The Rust pre-show resize is the single source of truth.
  },

  // onPrepare runs in the main process before any workers start.
  // This is the correct place to spawn tauri-driver so it is listening
  // on port 4444 before wdio workers attempt to create a WebDriver session.
  onPrepare: async () => {
    try {
      // Strip TAURI_DEV so it doesn't leak into the app binary at runtime
      const { TAURI_DEV: _drop, ...cleanEnv } = process.env;
      console.log(`[wdio] E2E mode: ${e2eMode}`);
      if (statefulDataDir) {
        mkdirSync(statefulDataDir, { recursive: true });
      }
      if (statefulWebviewDir) {
        mkdirSync(statefulWebviewDir, { recursive: true });
      }

      // Pre-create isolated config.json so the JournalPicker has exactly 1 journal configured
      // and does not read the developer's real config.json during E2E runs.
      if (isCleanMode && appConfigDir && diaryDataDir) {
        writeFileSync(
          join(appConfigDir, 'config.json'),
          JSON.stringify({
            journals: [{ id: 'e2e', name: 'E2E Journal', path: diaryDataDir }],
            active_journal_id: 'e2e',
          }),
        );
      }
      if (!isCleanMode && statefulAppDir && statefulDataDir) {
        mkdirSync(statefulAppDir, { recursive: true });
        // Seed config.json on first run only — leave it intact on subsequent runs so
        // diary content persists across test executions (the point of stateful mode).
        const statefulConfigPath = join(statefulAppDir, 'config.json');
        if (!existsSync(statefulConfigPath)) {
          writeFileSync(
            statefulConfigPath,
            JSON.stringify({
              journals: [
                { id: statefulJournalId, name: 'E2E Stateful Journal', path: statefulDataDir },
              ],
              active_journal_id: statefulJournalId,
            }),
          );
        }
      }

      tauriDriver = spawn('tauri-driver', nativeDriverArgs(), {
        stdio: 'inherit',
        env: {
          ...cleanEnv,
          ...(diaryDataDir
            ? {
                MINI_DIARIUM_DATA_DIR: diaryDataDir,
              }
            : {}),
          ...(appConfigDir
            ? {
                MINI_DIARIUM_APP_DIR: appConfigDir,
              }
            : {}),
          // Both lanes need the test viewport and must ignore saved window geometry.
          // The data, app and WebView paths above control persistence independently.
          MINI_DIARIUM_E2E: '1',
        },
      });
      await waitForDriverStartup(tauriDriver);
    } catch (error) {
      // WDIO logs ordinary onPrepare errors and still starts workers.
      throw new SevereServiceError(error instanceof Error ? error.message : String(error));
    }
  },

  // onComplete runs in the main process after all workers have finished.
  onComplete: () => {
    tauriDriver?.kill();
    removeTempDir(testDataDir);
    removeTempDir(testAppDir);
    removeTempDir(testWebviewDir);
  },
};
