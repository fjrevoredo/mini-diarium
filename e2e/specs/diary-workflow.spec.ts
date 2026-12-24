/**
 * E2E test: Core journal workflow
 *
 * Exercises the full app stack (real Tauri binary + real SQLite DB) as a user would:
 *   create journal → write an entry → lock → unlock → verify persistence
 *
 * Prerequisites:
 *   - `bun run tauri build --` must have been run
 *   - `tauri-driver` must be installed (`cargo install tauri-driver`)
 *   - Run via: `bun run test:e2e`
 */

import {
  authenticate,
  clickCalendarDay,
  connectToApp,
  isoDate,
  openJournal,
  openSidebar,
  typeText,
  waitForAutosave,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';
const TEST_TITLE = 'E2E Test Entry';
const TEST_BODY = 'This entry was written by the E2E test suite.';

// Compute dates once (at module load) so values cannot drift if a test run
// crosses midnight.
const now = new Date();
const TODAY_DATE = isoDate(now);
const TEST_DATE = isoDate(new Date(now.getFullYear(), now.getMonth(), Math.min(now.getDate(), 15)));

describe('Core journal workflow', () => {
  it('creates journal, writes an entry, locks, and verifies persistence after unlock', async () => {
    // 1. Navigate to the app; it auto-selects the pre-configured journal from
    //    config.json and transitions directly to the auth screen.
    await connectToApp();

    // 2. Auth screen: create (no journal yet) or unlock (journal exists). A new journal also
    //    shows the first-run onboarding tour.
    await openJournal(TEST_PASSWORD);

    // 3. Journal created and unlocked → MainLayout is now visible
    //    Sidebar starts collapsed; open it to access the calendar, then click the target date
    await clickCalendarDay(TEST_DATE);

    // 4. Write the entry title
    await $('[data-testid="title-input"]').waitForDisplayed({ timeout: 5000 });
    await $('[data-testid="title-input"]').setValue(TEST_TITLE);

    // 5. Write the entry body in the TipTap ProseMirror contenteditable div
    const editor = await $('.ProseMirror');
    await editor.click();
    await typeText(TEST_BODY); // the text has doubled letters

    // 6. Wait for the autosave
    await waitForAutosave(TEST_DATE);

    // 7. Lock the journal
    await $('[data-testid="lock-journal-button"]').click();

    // 8. Verify we are now on the unlock screen (journal locked)
    await $('[data-testid="password-unlock-input"]').waitForDisplayed({ timeout: 5000 });

    // 9. Unlock again to verify the entry was persisted
    await $('[data-testid="password-unlock-input"]').setValue(TEST_PASSWORD);
    await $('[data-testid="unlock-journal-button"]').click();

    // 10. Verify a fresh session baseline: unlock should select today.
    //     Sidebar starts collapsed after unlock; open it to access the calendar.
    await openSidebar();
    const todayButton = await $(`[data-testid="calendar-day-${TODAY_DATE}"]`);
    await todayButton.waitForDisplayed({ timeout: 10000 });
    const todayButtonClass = await todayButton.getAttribute('class');
    expect(todayButtonClass).toContain('interactive-primary');

    // 11. Navigate back to the saved date and verify persistence.
    if (TEST_DATE !== TODAY_DATE) {
      await clickCalendarDay(TEST_DATE);
    }

    // Wait for the entry to load from the DB (async) before asserting the title.
    // waitForDisplayed only checks element visibility, not value readiness.
    await browser.waitUntil(
      async () => (await $('[data-testid="title-input"]').getValue()) === TEST_TITLE,
      { timeout: 20000, timeoutMsg: `Title did not load "${TEST_TITLE}" within 20s` },
    );
  });

  // The other tests unlock in the process that wrote the entry. This one proves that a new process
  // opens the journal from the disk.
  it('shows the entry after the app is closed and started again', async () => {
    await browser.reloadSession();
    await connectToApp();
    expect(await authenticate(TEST_PASSWORD)).toBe('unlock');
    if (TEST_DATE !== TODAY_DATE) await clickCalendarDay(TEST_DATE);
    await browser.waitUntil(
      async () =>
        (await $('[data-testid="title-input"]').getValue()) === TEST_TITLE &&
        (await $('.ProseMirror').getText()).includes(TEST_BODY),
      { timeout: 20000, timeoutMsg: 'The entry did not load after the restart' },
    );
  });
});
