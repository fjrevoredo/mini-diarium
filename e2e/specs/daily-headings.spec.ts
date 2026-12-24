/**
 * E2E test: Daily headings
 *
 * Defines two headings in Preferences, inserts the second one from the toolbar, types under it,
 * then locks and unlocks. The entry and the heading list must both survive.
 *
 * The insert moves the focus from the menu to the editor, and the list makes a round trip through
 * the encrypted journal. The Vitest suite can show neither with the real WebView and database.
 *
 * The stateful lane keeps the journal between runs, so a rerun adds a new entry on the test day and
 * overwrites the heading list.
 */

import {
  clickCalendarDay,
  closePreferences,
  connectToApp,
  openJournal,
  previousMonthDay,
  showPreviousMonth,
  typeText,
  waitForAutosave,
  waitForRemoved,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';

const HEADINGS_DATE = previousMonthDay(10);

const HEADINGS = ['Gratitude', 'Plans for tomorrow'];
const TEXT_BEFORE = 'Written before the heading.';
const TEXT_UNDER = 'Written under the heading.';

describe('Daily headings', () => {
  it('inserts a heading from the toolbar and keeps the entry and the list after a lock', async () => {
    const openTestDate = async () => {
      await showPreviousMonth();
      await clickCalendarDay(HEADINGS_DATE);
    };

    const openWritingPreferences = async () => {
      await $('[data-testid="header-more-menu-trigger"]').waitForClickable({ timeout: 5000 });
      await $('[data-testid="header-more-menu-trigger"]').click();
      const item = $('[data-testid="header-more-menu-preferences-item"]');
      await item.waitForClickable({ timeout: 5000 });
      await item.click();
      await $('#pref-tab-writing').waitForClickable({ timeout: 5000 });
      await $('#pref-tab-writing').click();
      await $('[data-testid="daily-headings-add"]').waitForExist({ timeout: 5000 });
    };

    /** The blocks of the editor as `TAG:text`. Empty paragraphs are left out. */
    const editorBlocks = (): Promise<string[]> =>
      browser.execute(() =>
        Array.from(document.querySelector('.ProseMirror')?.children ?? [])
          .filter((el) => (el.textContent ?? '') !== '')
          .map((el) => `${el.tagName}:${el.textContent ?? ''}`),
      );

    const expectBlocks = async (expected: string[], message: string) => {
      let actual: string[] = [];
      const matches = async () => {
        actual = await editorBlocks();
        return JSON.stringify(actual) === JSON.stringify(expected);
      };
      await browser.waitUntil(matches, { timeout: 10000 }).catch(() => {
        throw new Error(`${message}. Editor: ${JSON.stringify(actual)}`);
      });
    };

    await connectToApp();
    await openJournal(TEST_PASSWORD);

    // ── Define the headings ──────────────────────────────────────────────────

    await openWritingPreferences();
    const inputs = () => $$('[data-testid="daily-headings-input"]');
    for (let i = 0; i < HEADINGS.length; i++) {
      if ((await inputs().length) <= i) {
        await $('[data-testid="daily-headings-add"]').scrollIntoView();
        await $('[data-testid="daily-headings-add"]').click();
        await browser.waitUntil(async () => (await inputs().length) > i, {
          timeout: 5000,
          timeoutMsg: `The field for heading ${i + 1} did not appear`,
        });
      }
      await inputs()[i].setValue(HEADINGS[i]);
      await browser.keys('Enter');
    }
    await closePreferences();

    // ── Insert the second heading and type under it ──────────────────────────

    await openTestDate();
    if ((await editorBlocks()).length > 0) {
      await $('[data-testid="entry-add-button"]').click();
      await browser.waitUntil(async () => (await editorBlocks()).length === 0, {
        timeout: 5000,
        timeoutMsg: 'No new entry opened',
      });
    }
    await $('.ProseMirror').click();
    await typeText(TEXT_BEFORE);

    const overflow = await $('[data-testid="toolbar-overflow"]');
    if (
      (await overflow.isDisplayed()) &&
      (await overflow.getAttribute('aria-expanded')) === 'false'
    ) {
      await overflow.click();
    }
    await $('[data-testid="daily-headings-button"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="daily-headings-button"]').click();
    const items = () => $$('[data-testid="daily-headings-item"]');
    await browser.waitUntil(async () => (await items().length) === HEADINGS.length, {
      timeout: 5000,
      timeoutMsg: 'The menu does not show the two headings',
    });
    await items()[1].waitForClickable({ timeout: 5000 });
    await items()[1].click();
    await waitForRemoved('[data-testid="daily-headings-item"]', 'The menu did not close');

    // No click here: the insert must leave the cursor under the heading.
    await typeText(TEXT_UNDER);
    const expected = [`P:${TEXT_BEFORE}`, `H2:${HEADINGS[1]}`, `P:${TEXT_UNDER}`];
    await expectBlocks(expected, 'The heading or the text is not at the correct position');
    await waitForAutosave(HEADINGS_DATE);

    // ── Lock, unlock, and check both ─────────────────────────────────────────

    await $('[data-testid="lock-journal-button"]').click();
    await $('[data-testid="password-unlock-input"]').waitForDisplayed({ timeout: 5000 });
    await $('[data-testid="password-unlock-input"]').setValue(TEST_PASSWORD);
    await $('[data-testid="unlock-journal-button"]').click();

    await openTestDate();
    await expectBlocks(expected, 'The entry did not survive the lock');

    await openWritingPreferences();
    const stored: string[] = [];
    for (const input of await inputs().getElements()) stored.push(await input.getValue());
    if (JSON.stringify(stored) !== JSON.stringify(HEADINGS)) {
      throw new Error(`The heading list did not survive the lock: ${JSON.stringify(stored)}`);
    }
    await closePreferences();
  });
});
