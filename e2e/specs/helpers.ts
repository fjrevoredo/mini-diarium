/**
 * Shared E2E helpers
 *
 * Hoisted from the auth/onboarding boilerplate that was copy-pasted across
 * `diary-workflow`, `search`, and `multi-entry`. Named `helpers.ts` (not a
 * `.spec.ts` file) so wdio's spec glob skips it while `e2e/tsconfig.json`
 * (which includes every `.ts` under `specs/`) still type-checks it.
 *
 * These functions rely on the wdio ambient globals (`browser`, `$`) — the same
 * ones the specs use — which resolve from the shared `e2e/tsconfig.json`
 * (`types: ["node", "webdriverio/async"]`). No per-file setup or extra imports.
 *
 * E2E session model: each spec file gets a fresh WebDriver session, so
 * tauri-driver launches a fresh (empty in-memory `DiaryState`) app process per
 * file. The journal DB lives on the shared on-disk temp dir, so every spec file
 * starts LOCKED. `authenticate()` therefore handles both the first-run
 * create+tour path and the subsequent unlock path — do not rely on cross-file
 * session state.
 */

/**
 * Wait until `src/index.tsx` has removed the `#app-loading` overlay. The overlay
 * covers `#root`, so a click before that point does not reach the app.
 */
async function waitForAppReady(): Promise<void> {
  await browser.waitUntil(
    () =>
      browser.execute(
        () =>
          document.readyState === 'complete' &&
          Boolean(document.querySelector('#root.loaded')) &&
          !document.getElementById('app-loading'),
      ),
    {
      timeout: 10000,
      interval: 100,
      timeoutMsg:
        'The app did not finish loading (#root.loaded is missing or #app-loading remains)',
    },
  );
}

/**
 * Wait until no element in the page matches `selector`.
 *
 * Use this after an action that closes a menu or a dialog, not
 * `$(selector).waitForExist({ reverse: true })` (`e2e/CLAUDE.md` gotcha 13).
 */
export async function waitForRemoved(selector: string, timeoutMsg: string): Promise<void> {
  await browser.waitUntil(
    async () =>
      (await browser.execute((sel: string) => document.querySelectorAll(sel).length, selector)) ===
      0,
    { timeout: 5000, interval: 100, timeoutMsg },
  );
}

/**
 * Navigate to the app URL and wait for the WebView to render.
 *
 * The WebDriver session connects before the window finishes loading its URL.
 */
export async function connectToApp(): Promise<void> {
  // WebView2 opens http://tauri.localhost/ itself. Navigating away can interrupt startup.
  if (process.platform !== 'win32') await browser.url('tauri://localhost');
  await waitForAppReady();
}

/**
 * Enable (or disable) a runtime feature flag, then reload so it takes effect.
 *
 * **Currently unused on purpose.** `inAppMenu` — the only flag that ever existed —
 * graduated in TODO-0065, leaving `src/state/feature-flags.ts` as dormant infra with
 * an empty flag union. This helper is kept alongside it because the reload gotcha it
 * encodes (see below, and `e2e/CLAUDE.md` gotcha #4) is expensive to rediscover and
 * applies to the next flag that lands.
 *
 * `src/state/feature-flags.ts` reads `localStorage['feature-flags']` once at
 * module-init (`createSignal(loadFlags())`), so seeding the key is not enough on
 * its own — the WebView must reload for the fresh value to be picked up. Call
 * this AFTER `connectToApp()` but BEFORE `authenticate()`: the reload lands back
 * on the (still locked) auth screen, so no unlock state is lost.
 *
 * The reload uses `browser.refresh()` (the WebDriver "Refresh" command), NOT
 * `browser.url('tauri://localhost')`. Navigating to the already-current URL is a
 * no-op on msedgedriver/WebView2 (Windows) — the page does not actually reload,
 * so `feature-flags.ts` never re-runs `loadFlags()` and the flag appears set in
 * localStorage yet the gated UI never renders. `refresh()` forces a genuine
 * reload on both WebView2 and WebKitGTK.
 */
export async function setFeatureFlag(flag: string, enabled: boolean): Promise<void> {
  await browser.execute(
    (key: string, f: string, on: boolean) => {
      let current: Record<string, unknown> = {};
      try {
        current = JSON.parse(localStorage.getItem(key) || '{}');
      } catch {
        current = {};
      }
      current[f] = on;
      localStorage.setItem(key, JSON.stringify(current));
    },
    'feature-flags',
    flag,
    enabled,
  );
  // Reload so feature-flags.ts re-reads localStorage at module-init.
  await browser.refresh();
  await waitForAppReady();
}

/**
 * Detect the auth screen and run the correct branch:
 *   - PasswordCreation (no journal yet — clean mode always, stateful first run)
 *   - PasswordPrompt   (journal exists — subsequent runs)
 *
 * Order-independent: works whichever spec file runs first, because each file's
 * fresh process starts locked (see the session-model note above).
 */
export async function authenticate(password: string): Promise<void> {
  const authScreen = await browser.waitUntil(
    async () => {
      // The seeded journal has no file yet, so a clean run starts on the missing-file screen.
      const missing = $('[data-testid="journal-missing-create-button"]');
      if (await missing.isDisplayed().catch(() => false)) await missing.click();
      const create = await $('[data-testid="password-create-input"]')
        .isDisplayed()
        .catch(() => false);
      const unlock = await $('[data-testid="password-unlock-input"]')
        .isDisplayed()
        .catch(() => false);
      if (create) return 'create' as const;
      if (unlock) return 'unlock' as const;
      return false;
    },
    {
      timeout: 10000,
      timeoutMsg: 'Neither password-create-input nor password-unlock-input appeared',
    },
  );

  if (authScreen === 'create') {
    await $('[data-testid="password-create-input"]').setValue(password);
    await $('[data-testid="password-repeat-input"]').setValue(password);
    await $('[data-testid="create-journal-button"]').click();
  } else {
    await $('[data-testid="password-unlock-input"]').setValue(password);
    await $('[data-testid="unlock-journal-button"]').click();
  }
}

/**
 * Types text into whatever element currently has focus, one character per
 * `browser.keys()` call.
 *
 * `browser.keys(str)` sends the whole string as a single WebDriver Actions
 * tick: every keyDown fires before any keyUp. On WebKitGTK (Linux CI), a
 * second keyDown for a key that is still "down" (no keyUp yet queued) is
 * read as key-repeat rather than a new keystroke, so the second half of any
 * doubled letter (e.g. "toggle", "add") is silently dropped — deterministically,
 * not flaky (reproduced identically across separate CI runs). `.setValue()`
 * does not have this problem (different WebDriver command), but is not an
 * option for a TipTap/ProseMirror body. Use this instead of `browser.keys()`
 * whenever the typed string may contain a doubled letter.
 */
export async function typeText(text: string): Promise<void> {
  for (const char of text) {
    await browser.keys(char);
  }
}

/**
 * Dismiss the first-run onboarding tour if it appears (only on journal creation).
 *
 * The tour mounts asynchronously after `startOnboarding()` fires, so we first
 * wait up to 3 s for the button to appear in DOM before deciding whether the
 * tour is present. `browser.execute()` fires native JS clicks (bypassing the
 * spotlight overlay's z-50 stacking interference with WebDriver's
 * click-interception check), and `waitForExist({ reverse: true })` polls until
 * the button is actually removed from the DOM.
 */
export async function dismissOnboardingTour(): Promise<void> {
  const nextBtn = $('[data-testid="onboarding-next-btn"]');
  const tourPresent = await nextBtn
    .waitForExist({ timeout: 3000 })
    .then(() => true)
    .catch(() => false);
  if (tourPresent) {
    for (let i = 0; i < 3; i++) {
      await browser.execute(() => {
        (document.querySelector('[data-testid="onboarding-next-btn"]') as HTMLElement)?.click();
      });
    }
    await nextBtn.waitForExist({ timeout: 5000, reverse: true });
  }
}

/** Open Preferences on the Backups tab and wait for its content. */
export async function openBackups(): Promise<void> {
  await $('[data-testid="header-more-menu-trigger"]').waitForClickable();
  await $('[data-testid="header-more-menu-trigger"]').click();
  await $('[data-testid="header-more-menu-preferences-item"]').click();
  await $('#pref-tab-backups').waitForClickable();
  await $('#pref-tab-backups').click();
  await $('[data-testid="backups-auto-toggle"]').waitForClickable();
}

export async function closePreferences(): Promise<void> {
  await browser.keys(['Escape']);
  await waitForRemoved('[data-testid="preferences-overlay"]', 'Preferences remained open');
}

/** Call a backend command, for the setup and cleanup of a fixture only. */
export async function invokeCommand<T>(
  command: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  return (await browser.execute(
    async (cmd: string, payload: Record<string, unknown>) => {
      const { invoke } = (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      return invoke(cmd, payload);
    },
    command,
    args,
  )) as T;
}

/**
 * Answer the native file dialogs with `path`, because WebDriver cannot use a native dialog.
 *
 * `__TAURI_INTERNALS__.invoke` is read-only, but every IPC call goes through `window.fetch`.
 * A reload removes the answers.
 */
export async function answerFileDialogs(path: string): Promise<void> {
  await browser.execute((answer: string) => {
    const w = window as unknown as { __e2eFetch?: typeof fetch };
    const original = (w.__e2eFetch ??= window.fetch.bind(window));
    window.fetch = async (input, init) => {
      const url = decodeURIComponent(input instanceof Request ? input.url : String(input));
      if (!/plugin:dialog\|(open|save)$/.test(url)) return original(input, init);
      return new Response(JSON.stringify(answer), {
        headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' },
      });
    };
  }, path);
}
