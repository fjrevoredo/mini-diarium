/**
 * E2E test: Header in-app actions
 *
 * Covers the in-app-reachable Header paths:
 *   - the `⋮` overflow menu → Preferences / Statistics / Import / Export
 *     (TODO-0061/0062). These were previously reachable only via the native OS
 *     menu bar, which `tauri-driver` cannot drive; `HeaderMoreMenu` surfaces them
 *     inside the WebView. Statistics/Import/Export are shallow "overlay opens"
 *     smoke checks (TODO-0064-01 scope discipline), not feature suites.
 *   - the day-navigation controls: ◀ / ▶ day buttons and the clickable date title
 *     that opens the Go to Date overlay (TODO-0063).
 *   - one keyboard-shortcut smoke check (TODO-0065). The native menu was reduced
 *     to Preferences + Quit and its accelerators were re-implemented as JS keydown
 *     handlers (`src/lib/keyboard-shortcuts.ts`); this is the only place that
 *     proves the JS layer really replaced the OS accelerators in a real WebView.
 *
 * The `⋮` menu is unconditional since the `inAppMenu` feature flag graduated
 * (TODO-0065) — no flag seeding is needed before it exists.
 *
 * Prerequisites:
 *   - `bun run tauri build --` must have been run
 *   - `tauri-driver` must be installed (`cargo install tauri-driver`)
 *   - Run via: `bun run test:e2e`
 */

import { Key } from 'webdriverio';
import { connectToApp, isoDate, openJournal, waitForAutosave } from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';

/**
 * Open the `⋮` overflow menu, click one item, and assert its overlay opens.
 *
 * Shared by every `⋮` → overlay smoke check so the near-identical open/click/
 * assert bodies are not copy-pasted (SonarCloud `new_duplicated_lines_density`
 * gate, `ci-gate-diagnosis` skill). Assumes the session is already unlocked (the
 * first `it` in the describe block establishes that and the rest reuse the
 * session). Leaves the overlay closed on exit so the next check starts clean.
 */
async function assertMenuItemOpensOverlay(itemTestId: string, overlayTestId: string) {
  const trigger = $('[data-testid="header-more-menu-trigger"]');
  await trigger.waitForClickable({ timeout: 10000 });
  await trigger.click();

  await $('[data-testid="header-more-menu-content"]').waitForDisplayed({ timeout: 5000 });

  const item = $(`[data-testid="${itemTestId}"]`);
  await item.waitForDisplayed({ timeout: 5000 });
  await item.click();

  const overlay = $(`[data-testid="${overlayTestId}"]`);
  const opened = await overlay
    .waitForDisplayed({ timeout: 5000 })
    .then(() => true)
    .catch(() => false);
  if (!opened) {
    // Kobalte renders menu items in a Portal; a plain WebDriver click can miss
    // through the portal overlay's hit-test. Fall back to a native JS click,
    // the same pattern the onboarding spec and Preferences check established.
    await browser.execute((id) => {
      (document.querySelector(`[data-testid="${id}"]`) as HTMLElement)?.click();
    }, itemTestId);
  }
  await overlay.waitForDisplayed({ timeout: 5000 });
  expect(await overlay.isDisplayed()).toBe(true);

  // Leave the session clean for the next check. Close is best-effort — "opens"
  // is the assertion that matters; a WebKitGTK/WebView2 focus-timing difference
  // on the close path must not red the run.
  await browser.keys(['Escape']);
  await overlay.waitForDisplayed({ timeout: 5000, reverse: true }).catch(() => {});
}

describe('Header in-app actions', () => {
  it('opens Preferences via the ⋮ overflow menu', async () => {
    // 1. Connect, auth (create or unlock), dismiss the tour if it appears. The `⋮`
    //    trigger lives in the Header right cluster (visible at 800×660; no
    //    browser.setWindowSize per e2e/AGENTS.md gotchas #2–3) and always renders.
    await connectToApp();
    await openJournal(TEST_PASSWORD);

    // 2. Open the ⋮ menu → Preferences and assert its overlay opens (helper
    //    handles open/click/assert + Escape cleanup).
    await assertMenuItemOpensOverlay('header-more-menu-preferences-item', 'preferences-overlay');
  });

  // The remaining ⋮ → overlay checks are shallow "opens" smoke checks
  // (TODO-0064-01 scope discipline), not feature suites. They run after the
  // Preferences test in the same session — the app is already unlocked on the
  // main screen, so no new auth is needed.
  // Opening Import/Export only calls setIs*Open(true); the native OS file dialog
  // fires on in-overlay buttons, not on mount, so focus-loss auto-lock is not a
  // concern for a mere "opens" check.
  it('opens Statistics via the ⋮ overflow menu', async () =>
    assertMenuItemOpensOverlay('header-more-menu-statistics-item', 'stats-overlay'));

  it('opens Import via the ⋮ overflow menu', async () =>
    assertMenuItemOpensOverlay('header-more-menu-import-item', 'import-overlay'));

  it('opens Export via the ⋮ overflow menu', async () =>
    assertMenuItemOpensOverlay('header-more-menu-export-item', 'export-overlay'));

  // The day-navigation controls (◀ / date title / ▶) landed in TODO-0063. These
  // run after the Preferences test in the same session, so the app is already
  // unlocked on the main screen.
  it('moves the day forward and back via the ◀ / ▶ Header buttons', async () => {
    const dateTitle = $('[data-testid="header-date-title"]');
    await dateTitle.waitForDisplayed({ timeout: 10000 });
    const before = await dateTitle.getText();

    // Previous day: the title text must change.
    const prev = $('[data-testid="header-prev-day-button"]');
    await prev.waitForClickable({ timeout: 5000 });
    await prev.click();
    await browser.waitUntil(async () => (await dateTitle.getText()) !== before, {
      timeout: 5000,
      timeoutMsg: 'Header date title did not change after clicking Previous day',
    });
    const afterPrev = await dateTitle.getText();
    expect(afterPrev).not.toBe(before);

    // Next day returns to the original date.
    const next = $('[data-testid="header-next-day-button"]');
    await next.waitForClickable({ timeout: 5000 });
    await next.click();
    await browser.waitUntil(async () => (await dateTitle.getText()) === before, {
      timeout: 5000,
      timeoutMsg: 'Header date title did not return to the original date after clicking Next day',
    });
    expect(await dateTitle.getText()).toBe(before);
  });

  // The one keyboard-shortcut check (TODO-0065, reworked for TODO-0126). Ctrl+[ used to
  // be an OS-level menu accelerator; it is now a JS keydown handler, and only a real
  // WebView run can prove the swap works. The shortcut jumps to the previous day *with
  // an entry* (the ◀ button steps one calendar day), so it must not land on an empty
  // calendar day directly before the current one. Unit tests cover the gap/tag-filter
  // logic; this proves the real key event reaches the entry-day handler.
  it('jumps over an empty day to the previous entry via the Ctrl+[ keyboard shortcut', async () => {
    const dateTitle = $('[data-testid="header-date-title"]');
    await dateTitle.waitForDisplayed({ timeout: 10000 });
    const today = await dateTitle.getText();

    /** Click a day button and return the new date title. */
    const step = async (button: 'prev' | 'next'): Promise<string> => {
      const from = await dateTitle.getText();
      await $(`[data-testid="header-${button}-day-button"]`).waitForClickable({ timeout: 5000 });
      await $(`[data-testid="header-${button}-day-button"]`).click();
      await browser.waitUntil(async () => (await dateTitle.getText()) !== from, {
        timeout: 5000,
        timeoutMsg: `Header date title did not change after a click on the ${button} day button`,
      });
      return dateTitle.getText();
    };

    // The day before is empty in a new journal. A stateful journal can have an entry there from an
    // earlier run, so read the entry marker of the calendar. The day cell is always mounted (a
    // collapsed sidebar only transforms it).
    const dayBefore = await step('prev');
    const dayBeforeLabel = await browser.execute(
      () =>
        document
          .querySelector('[data-testid^="calendar-day-"][aria-selected="true"]')
          ?.getAttribute('aria-label') ?? null,
    );
    expect(dayBeforeLabel).not.toBeNull();
    const dayBeforeHasEntry = (dayBeforeLabel ?? '').includes(', has entry');

    // Write an entry two days back, then return to today.
    const twoDaysBefore = await step('prev');
    const now = new Date();
    await $('[data-testid="title-input"]').setValue('Two days before');
    await waitForAutosave(isoDate(new Date(now.getFullYear(), now.getMonth(), now.getDate() - 2)));
    await step('next');
    expect(await step('next')).toBe(today);

    await browser.keys([Key.Ctrl, '[']);
    const expected = dayBeforeHasEntry ? dayBefore : twoDaysBefore;
    await browser
      .waitUntil(async () => (await dateTitle.getText()) !== today, { timeout: 5000 })
      .catch(() => undefined);
    expect(await dateTitle.getText()).toBe(expected);
  });

  it('opens the Go to Date overlay when the Header date title is clicked', async () => {
    const dateTitle = $('[data-testid="header-date-title"]');
    await dateTitle.waitForClickable({ timeout: 10000 });
    await dateTitle.click();

    // GoToDateOverlay has no data-testid; its date input (#date-input) is a
    // stable, unique marker that the dialog rendered.
    const dateInput = $('#date-input');
    await dateInput.waitForDisplayed({ timeout: 5000 });
    expect(await dateInput.isDisplayed()).toBe(true);

    // Close it again so the session is left clean for any later tests.
    await browser.keys(['Escape']);
    await dateInput
      .waitForDisplayed({ timeout: 5000, reverse: true })
      .catch(() => console.warn('Go to Date overlay did not close on Escape (non-fatal)'));
  });
});
