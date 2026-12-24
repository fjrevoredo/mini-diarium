/**
 * E2E test: two entries on one day survive a lock and an unlock (Scenario A).
 */

import {
  clickCalendarDay,
  connectToApp,
  emptyDay,
  openJournal,
  previousMonthDay,
  showPreviousMonth,
  waitForAutosave,
  waitForBody,
  waitForEntryButtons,
  waitForTitle,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';
const MULTI_DATE_1 = previousMonthDay(1);

const ENTRY_1_BODY = 'First entry for multi-entry test.';
// Second entry uses the title field (via setValue) rather than the ProseMirror body.
// After clicking "+", focus lands on the "+" button and waitForCounter polling doesn't
// restore editor focus — so browser.keys() into ProseMirror is unreliable here.
// Using title-input.setValue() is deterministic and matches the persistence-check pattern
// already established in diary-workflow.spec.ts.
const ENTRY_2_TITLE = 'Second entry (persistence check)';

describe('Multi-entry persistence', () => {
  it('keeps both entries of a day across a lock and an unlock', async () => {
    await connectToApp();
    await openJournal(TEST_PASSWORD);
    await emptyDay(MULTI_DATE_1);
    await $('[data-testid="toggle-sidebar-button"]').waitForClickable({ timeout: 10000 });

    // ── Scenario A: Multi-entry persistence ──────────────────────────────────
    // Creates 2 entries on MULTI_DATE_1, locks the journal, unlocks it, and verifies
    // both entries survive: the counter still shows "/ 2" and the newest entry's content
    // is visible (loadEntriesForDate opens the newest entry after unlock).

    await showPreviousMonth();
    await clickCalendarDay(MULTI_DATE_1);

    // Write the first entry
    const editor = await $('.ProseMirror');
    await editor.click();
    await browser.keys(ENTRY_1_BODY);
    await waitForAutosave(MULTI_DATE_1);

    // Add a second entry and write its body
    await $('[data-testid="entry-add-button"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-add-button"]').click();
    await waitForEntryButtons(2, 'entry number button 2 should appear after clicking "+"');

    // Write the second entry via the title field (setValue is deterministic; after clicking "+"
    // focus is on the button and browser.keys() into ProseMirror is unreliable from E2E).
    // handleTitleInput → debouncedSave() so the entry persists even with an empty body.
    // Let the new blank entry's editor settle (DiaryEditor createEffect microtask).
    // This pause is no longer race-critical: the justCreatedEntryId guard in onSetContent
    // suppresses the auto-delete debounce for a freshly created entry, so typing the
    // title at any point after this is safe regardless of debounce timing.
    await waitForBody('', 'The new blank entry did not open');
    await browser.pause(500);
    await $('[data-testid="title-input"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="title-input"]').setValue(ENTRY_2_TITLE);
    await waitForAutosave(MULTI_DATE_1);

    // Lock the journal
    await $('[data-testid="lock-journal-button"]').click();
    await $('[data-testid="password-unlock-input"]').waitForDisplayed({ timeout: 5000 });

    // Unlock and navigate back to the test date
    await $('[data-testid="password-unlock-input"]').setValue(TEST_PASSWORD);
    await $('[data-testid="unlock-journal-button"]').click();
    // Calendar remounts after unlock and resets to the current month — navigate back.
    await showPreviousMonth();
    await clickCalendarDay(MULTI_DATE_1);

    // Both entries must have survived the lock/unlock cycle.
    // Counter "/ 2" confirms both exist; title check confirms we're on the newest entry.
    await waitForEntryButtons(
      2,
      'both entries should survive lock/unlock (entry number button 2 visible)',
    );
    await waitForTitle(ENTRY_2_TITLE, 'The newest entry did not load after the unlock');

    await $('[data-testid="entry-number-button-1"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-number-button-1"]').click();
    await waitForBody(ENTRY_1_BODY, 'The first entry did not survive the lock and unlock');
  });
});
