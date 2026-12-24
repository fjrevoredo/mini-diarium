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
 * E2E session model: each spec file gets its own app process, journal, app config and WebView
 * profile (`e2e/session.ts`), and spec files run at the same time. A spec file must create every
 * state that it needs. In the clean lane the journal does not exist yet. In the stateful lane the
 * journal of the same spec file comes back in the next run, so `openJournal()` handles both.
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
 *   - PasswordCreation (no journal yet: clean lane, stateful first run)
 *   - PasswordPrompt   (journal exists: after a lock or a restart, stateful reruns)
 *
 * Returns the branch.
 */
export async function authenticate(password: string): Promise<'create' | 'unlock'> {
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
  return authScreen;
}

/** Create or unlock the journal, and finish the onboarding tour, which only a new journal has. */
export async function openJournal(password: string): Promise<void> {
  if ((await authenticate(password)) === 'create') await dismissOnboardingTour();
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
 * Finish the first-run onboarding tour, which must appear after the creation of a journal.
 *
 * `browser.execute()` fires native JS clicks, because the spotlight overlay (z-50) covers the
 * button for the click check of WebDriver.
 */
async function dismissOnboardingTour(): Promise<void> {
  const next = '[data-testid="onboarding-next-btn"]';
  await $(next).waitForExist({ timeoutMsg: 'A new journal did not show the onboarding tour' });
  for (let i = 0; i < 3; i++) {
    await browser.execute((sel: string) => {
      document.querySelector<HTMLElement>(sel)?.click();
    }, next);
  }
  await waitForRemoved(next, 'The onboarding tour did not close');
}

/**
 * Wait until the open entry of `date` is stored with exactly the title and the text that the editor
 * shows. Another entry of that day with the same text does not count.
 *
 * Use this after typing, not a fixed pause for the autosave debounce: it ends as soon as the entry
 * is stored, and it fails if the entry is never stored.
 */
export async function waitForAutosave(date: string): Promise<void> {
  let state: { shown: string; open: number; stored: string[] } = {
    shown: '',
    open: -1,
    stored: [],
  };
  await browser
    .waitUntil(
      async () => {
        state = await browser.execute(async (day: string) => {
          const { invoke } = (
            window as unknown as {
              __TAURI_INTERNALS__: {
                invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
              };
            }
          ).__TAURI_INTERNALS__;
          const session = await invoke('editor_session');
          const entries = (await invoke('get_entries_for_date', { session, date: day })) as {
            title: string;
            text: string;
          }[];
          const textOf = (html: string) =>
            new DOMParser().parseFromString(html, 'text/html').body.textContent ?? '';
          const title =
            document.querySelector<HTMLInputElement>('[data-testid="title-input"]')?.value ?? '';
          const body = document.querySelector('.ProseMirror')?.textContent ?? '';
          // The buttons go from the oldest entry to the newest one, and the command returns the
          // newest entry first. A day with one entry has no buttons.
          const buttons = Array.from(
            document.querySelectorAll('[data-testid^="entry-number-button-"]'),
          );
          const current = buttons.findIndex((el) => el.getAttribute('aria-current') === 'true');
          const open = buttons.length === 0 ? 0 : current;
          entries.reverse();
          return {
            shown: JSON.stringify([title, body]),
            open: entries.length === Math.max(1, buttons.length) ? open : -1,
            stored: entries.map((entry) => JSON.stringify([entry.title, textOf(entry.text)])),
          };
        }, date);
        return state.shown !== '["",""]' && state.stored[state.open] === state.shown;
      },
      { timeout: 10000, interval: 100 },
    )
    .catch((error: Error) => {
      throw new Error(
        `The autosave did not store the entry of ${date}. Editor: ${state.shown}. ` +
          `Journal: ${state.stored.join(', ') || 'no entry'}. ${error.message}`,
      );
    });
}

/** A date as the `YYYY-MM-DD` of the local time zone. */
export function isoDate(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/**
 * A day of the previous month. It is always in the past, and days 1 to 28 always exist. The
 * calendar starts on the current month after each unlock, so call `showPreviousMonth()` first.
 */
export function previousMonthDay(day: number): string {
  const now = new Date();
  return isoDate(new Date(now.getFullYear(), now.getMonth() - 1, day));
}

async function waitForSidebarExpanded(expected: boolean, timeoutMsg: string): Promise<void> {
  await browser.waitUntil(
    async () =>
      (await $('[data-testid="toggle-sidebar-button"]').getAttribute('aria-expanded')) ===
      String(expected),
    { timeout: 5000, timeoutMsg },
  );
}

export async function openSidebar(): Promise<void> {
  const toggle = $('[data-testid="toggle-sidebar-button"]');
  await toggle.waitForExist({ timeout: 10000 });
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') {
    await toggle.waitForClickable({ timeout: 10000 });
    await toggle.click();
    await waitForSidebarExpanded(true, 'Sidebar did not open in time');
  }
  // aria-expanded updates before the CSS transform finishes. WebKitGTK can report a day button as
  // clickable while the overlay is still moving, then deliver the pointer event to neither the
  // button nor the sidebar handler. Wait for the actual transformed position.
  await browser.waitUntil(async () => (await $('#sidebar').getLocation('x')) >= 0, {
    timeout: 5000,
    timeoutMsg: 'Sidebar was marked open but did not finish its slide-in transition',
  });
}

export async function showPreviousMonth(): Promise<void> {
  await openSidebar();
  await $('[aria-label="Previous month"]').waitForClickable({ timeout: 5000 });
  await $('[aria-label="Previous month"]').click();
}

export async function clickCalendarDay(
  date: string,
  waitForDay: 'clickable' | 'displayed' = 'clickable',
): Promise<void> {
  await openSidebar();
  const dayButton = $(`[data-testid="calendar-day-${date}"]`);
  if (waitForDay === 'clickable') {
    await dayButton.waitForClickable({ timeout: 10000 });
  } else {
    await dayButton.waitForDisplayed({ timeout: 10000 });
  }
  await dayButton.click();
  await waitForSidebarExpanded(false, `Sidebar did not close after selecting ${date}`);
  await $('[data-testid="title-input"]').waitForDisplayed({ timeout: 5000 });
}

/** Wait until the open day has exactly `expectedTotal` entries (2 or more). */
export async function waitForEntryButtons(expectedTotal: number, msg: string): Promise<void> {
  await browser.waitUntil(
    async () =>
      (await $$('[data-testid^="entry-number-button-"]').length) === expectedTotal &&
      (await $(`[data-testid="entry-number-button-${expectedTotal}"]`).isDisplayed()),
    { timeout: 10000, timeoutMsg: msg },
  );
}

/** Wait until the title of the open entry is exactly `title`. */
export async function waitForTitle(title: string, msg: string): Promise<void> {
  await browser.waitUntil(
    async () => (await $('[data-testid="title-input"]').getValue()) === title,
    { timeout: 10000, timeoutMsg: msg },
  );
}

/** Wait until the body of the open entry is exactly `body`, not only contains it. */
export async function waitForBody(body: string, msg: string): Promise<void> {
  let shown = '';
  await browser
    .waitUntil(
      async () => {
        shown = ((await $('.ProseMirror').getText()) ?? '').trim();
        return shown === body;
      },
      { timeout: 10000 },
    )
    .catch(() => {
      throw new Error(`${msg}. Expected: "${body}". Editor: "${shown}"`);
    });
}

/**
 * Delete all entries of `date`, which must not be the open day. In the stateful lane, entries of the
 * previous run could otherwise satisfy an assertion about the entries that this run writes.
 */
export async function emptyDay(date: string): Promise<void> {
  const session = await invokeCommand<string>('editor_session');
  const read = () => invokeCommand<{ id: number }[]>('get_entries_for_date', { session, date });
  for (const { id } of await read()) await invokeCommand('delete_entry', { session, id });
  expect(await read()).toEqual([]);
}

export async function toggleTimeline(): Promise<void> {
  const btn = $('[data-testid="timeline-toggle-button"]');
  await btn.waitForClickable({ timeout: 10000 });
  await btn.click();
}

/**
 * Wait until the main area shows the Timeline or the editor. The app stores the open entry before it
 * changes the view, so the old view can stay for some time after `toggleTimeline()`.
 */
export async function waitForView(view: 'timeline' | 'editor'): Promise<void> {
  await browser.waitUntil(
    async () =>
      (await $('[data-testid="timeline-toggle-button"]').getAttribute('aria-pressed')) ===
        String(view === 'timeline') &&
      (await $$('[data-testid="title-input"]').length) === (view === 'editor' ? 1 : 0),
    { timeout: 10000, timeoutMsg: `The ${view} did not show after the toggle` },
  );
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
