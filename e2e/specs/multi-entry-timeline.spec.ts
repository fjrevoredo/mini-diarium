/**
 * E2E test: typing and then opening the Timeline at once must not wipe the body (Scenario E,
 * TODO-0089).
 *
 * Uses real TipTap, which the Vitest suite cannot: the mock editor there cannot reproduce real
 * destroy/teardown timing.
 */

import {
  clickCalendarDay,
  connectToApp,
  openJournal,
  previousMonthDay,
  showPreviousMonth,
  toggleTimeline,
  typeText,
  waitForAutosave,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';
const MULTI_DATE_4 = previousMonthDay(4);
// A titled, non-blank entry — the wipe kept the title and emptied the body, so both must be
// asserted.
const SCENARIO_E_TITLE = 'Body wipe regression';
const SCENARIO_E_BODY = 'This body must survive a Timeline toggle.';

describe('Timeline toggle while typing', () => {
  it('keeps the title, the body and the last typed text', async () => {
    await connectToApp();
    await openJournal(TEST_PASSWORD);
    await $('[data-testid="toggle-sidebar-button"]').waitForClickable({ timeout: 10000 });

    // ── Scenario E: type-then-toggle-Timeline must not wipe the body (TODO-0089) ──
    // The reported symptom was an entry row surviving with its title intact and its body
    // blank — i.e. save_entry(id, title, ''). It happened when the editor committed WHICH
    // entry it was editing before it knew WHAT that entry contained, so the flush that
    // runs on unmount paired a real id+title with an empty document. The Timeline toggle
    // is a plain <Show> swap in MainLayout, so it unmounts EditorPanel outright.

    await showPreviousMonth();
    await clickCalendarDay(MULTI_DATE_4);
    await browser.pause(1000); // let loadEntriesForDate(MULTI_DATE_4) settle before seeding

    // Seed a persisted entry with both a title and a body.
    await $('[data-testid="title-input"]').setValue(SCENARIO_E_TITLE);
    const editorE = await $('.ProseMirror');
    await editorE.click();
    // typeText, not browser.keys(): SCENARIO_E_BODY contains a doubled letter
    // ("toggle") — see typeText's doc comment in helpers.ts.
    await typeText(SCENARIO_E_BODY);
    await waitForAutosave(MULTI_DATE_4);

    // Seed sanity-check: without this, a seeding failure is indistinguishable from the
    // wipe the loop below is meant to detect (both leave the body missing).
    await browser.waitUntil(
      async () => ((await $('.ProseMirror').getText()) ?? '').includes(SCENARIO_E_BODY),
      { timeout: 5000, timeoutMsg: 'Scenario E: seed body never reached the editor' },
    );
    await browser.waitUntil(
      async () => (await $('[data-testid="title-input"]').getValue()) === SCENARIO_E_TITLE,
      { timeout: 5000, timeoutMsg: 'Scenario E: seed title never reached the editor' },
    );

    // Three type-then-immediately-toggle cycles. No pause between the keystrokes and the
    // toggle: the whole point is to land inside the 500 ms debounce window, which is where
    // the wipe used to happen. The repeat covers the "under load" variant.
    for (let i = 1; i <= 3; i++) {
      const appended = ` add${i}`;
      const editorLoop = await $('.ProseMirror');
      await editorLoop.click();
      await browser.keys(['End']);
      // typeText, not browser.keys(): "add1"/"add2"/"add3" contain a doubled
      // letter ("add") — see typeText's doc comment in helpers.ts.
      await typeText(appended);
      await toggleTimeline(); // → Timeline (unmounts EditorPanel mid-debounce)
      await browser.pause(500);
      await toggleTimeline(); // → back to the editor (remounts + reloads the date)
      await $('[data-testid="title-input"]').waitForDisplayed({ timeout: 10000 });

      // THE REGRESSION GUARD: the title must survive AND the body must still be there.
      // A wipe leaves the title intact and the body empty, so asserting only on the title
      // would pass against the bug.
      await browser.waitUntil(
        async () => (await $('[data-testid="title-input"]').getValue()) === SCENARIO_E_TITLE,
        { timeout: 10000, timeoutMsg: `Scenario E cycle ${i}: title lost after Timeline toggle` },
      );
      await browser.waitUntil(
        async () => ((await $('.ProseMirror').getText()) ?? '').includes(SCENARIO_E_BODY),
        {
          timeout: 10000,
          timeoutMsg: `Scenario E cycle ${i}: entry body was wiped by the Timeline toggle (TODO-0089)`,
        },
      );
    }

    // The typed additions must have been flushed on unmount, not dropped: dispose() now
    // snapshots and writes rather than merely cancelling the pending debounce.
    await browser.waitUntil(
      async () => ((await $('.ProseMirror').getText()) ?? '').includes('add3'),
      {
        timeout: 10000,
        timeoutMsg: 'Scenario E: the last typed text was dropped instead of flushed on unmount',
      },
    );
  });
});
