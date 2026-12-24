/**
 * E2E test: the entry navigation bar of a day with more than one entry.
 *
 *   Scenario B — Regression (v0.4.9 Variant 1): "+" must stay enabled after navigating
 *                back to entry 1 via "←" from a blank entry 2
 *   Scenario C — Regression (v0.4.9 Variant 2): "+" must stay enabled after switching
 *                to another day (which auto-deletes the blank entry 2) and switching back
 *   Scenario D — Direct jump via the `← 1 2 →` number bar. Doubles as the guard for the
 *                title-input focus steal (TODO-0089): if TitleEditor re-focuses itself when
 *                dayEntries changes, the tail of DATE_3_BODY is typed into entry 1's title
 */

import {
  clickCalendarDay,
  connectToApp,
  openJournal,
  previousMonthDay,
  showPreviousMonth,
  waitForAutosave,
  waitForEntryButtons,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';
const MULTI_DATE_2 = previousMonthDay(2);
const MULTI_DATE_3 = previousMonthDay(3);

const ENTRY_1_BODY = 'First entry for multi-entry test.';
// Not the text of MULTI_DATE_2, so that the text shows which day is open.
const DATE_3_BODY = 'Another day of the multi-entry test.';

describe('Multi-entry navigation', () => {
  it('keeps "+" enabled across navigation and jumps to an entry by its number', async () => {
    const waitForBody = (text: string, timeoutMsg: string) =>
      browser.waitUntil(async () => ((await $('.ProseMirror').getText()) ?? '').includes(text), {
        timeout: 10000,
        timeoutMsg,
      });

    await connectToApp();
    await openJournal(TEST_PASSWORD);
    await $('[data-testid="toggle-sidebar-button"]').waitForClickable({ timeout: 10000 });

    // ── Scenario B: "+" enabled after backward navigation (v0.4.9 Variant 1) ──
    // Regression: clicking "+", getting a blank 2nd entry, then navigating back with "←"
    // left the "+" permanently disabled. Fixed by the `editorIsEmpty` reactive signal.

    // Navigate to a fresh date with no prior entries.
    await showPreviousMonth();
    await clickCalendarDay(MULTI_DATE_2);

    // Write a first entry
    const editorB = await $('.ProseMirror');
    await editorB.click();
    await browser.keys(ENTRY_1_BODY);
    await waitForAutosave(MULTI_DATE_2);

    // Click "+" — creates a blank second entry (counter shows "2 / 2")
    await $('[data-testid="entry-add-button"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-add-button"]').click();
    await waitForEntryButtons(
      2,
      'entry number button 2 should appear after clicking "+" in scenario B',
    );

    // Navigate back to entry 1 with "←" — entry 1 has real content
    await $('[data-testid="entry-prev-button"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-prev-button"]').click();

    // THE REGRESSION GUARD: "+" must be enabled once TipTap loads entry 1's content.
    // Before the fix, editorIsEmpty was stale (still true from the blank entry), keeping
    // addDisabled=true even though the loaded entry had content.
    await browser.waitUntil(async () => $('[data-testid="entry-add-button"]').isEnabled(), {
      timeout: 5000,
      timeoutMsg: '"+" button stuck disabled after backward navigation (v0.4.9 Variant 1)',
    });

    // ── Scenario C: "+" enabled after day switch with blank entry (v0.4.9 Variant 2) ──
    // Regression: creating a blank 2nd entry and switching to another day triggered a
    // debounced blank-entry deletion that called setPendingEntryId(null), leaving "+"
    // permanently disabled when switching back. Fixed by auto-navigating to the
    // nearest remaining entry after blank deletion in saveCurrentById.
    //
    // Sidebar note: clicking a *different* date closes the mobile overlay sidebar (UX
    // auto-close). Scenario B just clicked MULTI_DATE_2, so the sidebar is now closed.
    // Every calendar interaction in this scenario must explicitly reopen the sidebar first.

    // Navigate to another fresh date
    await clickCalendarDay(MULTI_DATE_3);

    // Write a first entry
    const editorC = await $('.ProseMirror');
    await editorC.click();
    await browser.keys(DATE_3_BODY);
    await waitForAutosave(MULTI_DATE_3);

    // Click "+" — creates a blank second entry
    await $('[data-testid="entry-add-button"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-add-button"]').click();
    await waitForEntryButtons(
      2,
      'entry number button 2 should appear after clicking "+" in scenario C',
    );
    // addEntry() is still finishing (getAllEntryDates is async). Wait for it to complete so
    // setEntryDates() doesn't fire a calendar re-render while we're trying to click a day.
    await browser.pause(1000);

    // Switch to MULTI_DATE_2. Switching to another date leaves the blank entry 2 alive in
    // the DB; it will be auto-deleted via the debounce when we reload MULTI_DATE_3 next.
    // MULTI_DATE_2 (last month day 2) is always different from MULTI_DATE_3 (last month day 3).
    // Use waitForDisplayed (not waitForClickable) — addEntry's async setEntryDates call can
    // trigger a calendar re-render that momentarily causes elementFromPoint to miss the button.
    await clickCalendarDay(MULTI_DATE_2, 'displayed');
    // The load must complete before the switch back.
    await waitForBody(ENTRY_1_BODY, 'The entry of the other day did not load');

    // Switch back to MULTI_DATE_3. loadEntriesForDate loads blank entry 2 as current, fires
    // setContent('') → 500 ms debounce → saveCurrentById deletes blank entry 2 and auto-navigates
    // to entry 1 (the v0.4.9 Variant 2 fix).
    await clickCalendarDay(MULTI_DATE_3, 'displayed');

    // The "+" of MULTI_DATE_2 is enabled, so check the button only after entry 1 of this day opened.
    await waitForBody(DATE_3_BODY, 'Entry 1 did not open after the switch back');

    // THE REGRESSION GUARD: "+" must be enabled. Before the fix, saveCurrentById set
    // pendingEntryId(null) after deleting the blank entry, leaving "+" disabled on switch-back.
    await browser.waitUntil(async () => $('[data-testid="entry-add-button"]').isEnabled(), {
      timeout: 5000,
      timeoutMsg: '"+" button stuck disabled after day switch (v0.4.9 Variant 2)',
    });
    // ── Scenario D: Direct jump via number button ──────────────────────────
    // Navigate directly to entry 1 by clicking its number button while on entry 2.
    // This validates the new `← 1 2 →` clickable number bar end-to-end.

    // We're currently on MULTI_DATE_3 with 1 surviving entry (blank entry was auto-deleted).
    // Add a second entry so we have 2 entries to navigate between.
    await browser.waitUntil(async () => $('[data-testid="entry-add-button"]').isEnabled(), {
      timeout: 5000,
      timeoutMsg: '"+" button not enabled before Scenario D',
    });
    await $('[data-testid="entry-add-button"]').click();
    await browser.pause(500);
    await $('[data-testid="title-input"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="title-input"]').setValue('Second entry for direct jump');
    await waitForAutosave(MULTI_DATE_3);

    // Confirm we have 2 entries and are on entry 2
    await waitForEntryButtons(2, 'Scenario D: should have 2 entries');
    await browser.waitUntil(
      async () =>
        (await $('[data-testid="title-input"]').getValue()) === 'Second entry for direct jump',
      { timeout: 5000, timeoutMsg: 'Scenario D: should be on entry 2' },
    );

    // Click number button 1 to jump directly to entry 1
    await $('[data-testid="entry-number-button-1"]').waitForClickable({ timeout: 5000 });
    await $('[data-testid="entry-number-button-1"]').click();

    // Verify we jumped to entry 1 — its title should be empty (only body was set).
    // This also guards the title-input focus-steal regression: if TitleEditor re-focuses
    // itself when dayEntries changes, the tail of DATE_3_BODY lands in entry 1's title
    // instead of its body, and this assertion sees that leftover title. See TODO-0089.
    await browser.waitUntil(
      async () => (await $('[data-testid="title-input"]').getValue()) === '',
      {
        timeout: 5000,
        timeoutMsg: 'Scenario D: direct jump to entry 1 failed (title should be empty)',
      },
    );

    // Verify entry 1 number button is now active
    const activeBtn = await $(`[data-testid="entry-number-button-1"][aria-current='true']`);
    await activeBtn.waitForExist({
      timeout: 5000,
      timeoutMsg: 'Scenario D: entry-number-button-1 should be active',
    });
  });
});
