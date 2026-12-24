/**
 * E2E test: entry persistence consent gate (Scenario F, TODO-0104).
 *
 * Erasing a real entry's content and toggling Timeline must show an in-app confirm dialog that
 * resists Escape/backdrop dismissal (UX-GATE #15), only acting on an explicit Cancel/Confirm
 * click. The Vitest suite cannot fully substitute for this real dialog round trip. The dialog is
 * in-app DOM content rather than a native OS window.
 */

import { Key } from 'webdriverio';
import {
  clickCalendarDay,
  connectToApp,
  emptyDay,
  openJournal,
  previousMonthDay,
  showPreviousMonth,
  toggleTimeline,
  typeText,
  waitForAutosave,
  waitForBody,
  waitForRemoved,
  waitForTitle,
  waitForView,
} from './helpers';

const TEST_PASSWORD = 'e2e-test-password-123';
const MULTI_DATE_5 = previousMonthDay(5);
const SCENARIO_F_TITLE = 'Consent gate regression';
const SCENARIO_F_BODY = 'This entry must not vanish without asking first.';

describe('Entry persistence consent gate', () => {
  it('asks before an erased entry is deleted, and Cancel restores it', async () => {
    await connectToApp();
    await openJournal(TEST_PASSWORD);
    await emptyDay(MULTI_DATE_5);
    await $('[data-testid="toggle-sidebar-button"]').waitForClickable({ timeout: 10000 });

    // ── Scenario F: entry persistence consent gate (TODO-0104) ────────────────
    // A user erases real content and toggles Timeline — before this plan the entry was
    // silently deleted. An in-app confirm dialog must appear, resist Escape/backdrop
    // dismissal (UX-GATE #15), and only act on an explicit Cancel/Confirm click.
    //
    // Sequencing choice: waits past the 500 ms autosave debounce before toggling
    // Timeline, rather than toggling immediately after clearing. This deliberately lets
    // the debounce's own deleteEntryIfEmpty attempt fire and get refused by Milestone 1's
    // backend on-disk check FIRST, so the guard's subsequent entryHasContent() read is
    // exercised against a real prior refusal — the strongest test of how the backend
    // safety net and the frontend guard interact — rather than a body that was typed and
    // immediately toggled away from before any write was ever attempted.

    // Erase the title and the body with real key events. All keys of one field go in one command,
    // and the body text is measured first, so that no 500 ms pause separates the two fields. In such
    // a pause, the autosave would store the empty title, and Cancel would then restore that.
    const eraseEntry = async () => {
      // Measure the content and do not assume a fixture length (e2e/CLAUDE.md gotcha 7).
      const length = ((await $('.ProseMirror').getText()) ?? '').length;
      const eraseTitle = browser.action('key').down(Key.Ctrl).down('a').up('a').up(Key.Ctrl);
      const eraseBody = browser.action('key').down(Key.Ctrl).down(Key.End).up(Key.End).up(Key.Ctrl);
      eraseTitle.down(Key.Backspace).up(Key.Backspace);
      // A keyUp after each keyDown, because WebKitGTK drops repeated keys (gotcha 5).
      for (let i = 0; i < length; i++) eraseBody.down(Key.Backspace).up(Key.Backspace);

      await $('[data-testid="title-input"]').click();
      await eraseTitle.perform();
      await $('.ProseMirror').click();
      await eraseBody.perform();
    };

    await showPreviousMonth();
    await clickCalendarDay(MULTI_DATE_5);
    await browser.pause(1000); // let loadEntriesForDate(MULTI_DATE_5) settle before seeding

    // Seed a persisted entry with real content.
    await $('[data-testid="title-input"]').setValue(SCENARIO_F_TITLE);
    const editorF = await $('.ProseMirror');
    await editorF.click();
    await typeText(SCENARIO_F_BODY);
    await waitForAutosave(MULTI_DATE_5);

    // Seed sanity-check: without this, a seeding failure is indistinguishable from the
    // deletion the rest of this scenario is meant to guard against.
    await waitForTitle(SCENARIO_F_TITLE, 'Scenario F: seed title never reached the editor');
    await waitForBody(SCENARIO_F_BODY, 'Scenario F: seed body never reached the editor');

    // Erase both fields via real keystrokes.
    await eraseEntry();
    await waitForTitle('', 'Scenario F: title did not clear');
    await waitForBody('', 'Scenario F: body did not clear');

    // Wait past the debounce (see sequencing note above) before toggling.
    await browser.pause(700);

    await toggleTimeline();

    // The confirm dialog must appear.
    await $('[data-testid="confirm-dialog"]').waitForDisplayed({ timeout: 5000 });

    // UX-GATE scenario #15: Escape must be inert — dialog stays open.
    await browser.keys(['Escape']);
    await browser.pause(300);
    expect(await $('[data-testid="confirm-dialog"]').isDisplayed()).toBe(true);

    // UX-GATE scenario #15: an outside backdrop click must also be inert. The dialog card
    // is a centered max-w-md box; a click near the viewport's top-left corner lands on the
    // dimmed overlay behind it, not the card. Kobalte's modal sets `pointer-events: none`
    // on <body> while open (only the overlay div gets `auto` back), so a WebDriver element
    // click — on body or the overlay — fails actionability checks; dispatch a raw
    // viewport-origin pointer action instead, which targets no element and so isn't
    // subject to that check (see e2e/CLAUDE.md gotcha #9).
    await browser
      .action('pointer')
      .move({ x: 50, y: 50, origin: 'viewport' })
      .down()
      .up()
      .perform();
    await browser.pause(300);
    expect(await $('[data-testid="confirm-dialog"]').isDisplayed()).toBe(true);

    // Cancel — the app stays on the editor, the entry was never deleted on disk, and the
    // editor now shows the real seeded content again instead of the blank state that
    // triggered the dialog (entry-persistence-cancel-restore-plan.md).
    await $('[data-testid="confirm-dialog-cancel-button"]').click();
    await waitForRemoved('[data-testid="confirm-dialog"]', 'The confirm dialog did not close');
    expect(await $('[data-testid="timeline-toggle-button"]').getAttribute('aria-pressed')).toBe(
      'false',
    );
    await waitForTitle(SCENARIO_F_TITLE, 'Scenario F: title was not restored after Cancel');
    await waitForBody(SCENARIO_F_BODY, 'Scenario F: body was not restored after Cancel');

    // Toggling again immediately (without re-erasing) must NOT re-ask: Cancel's restore
    // put the editor's live title/body back in sync with what's on disk, so this is now
    // an ordinary navigation away from unmodified content, not a silent-loss risk. This
    // is a direct, necessary consequence of the cancel-restore fix — see
    // entry-persistence-cancel-restore-plan.md's Task 10 Decision Notes for why the
    // original "toggling again re-asks" assumption in this plan's Task 5 no longer holds.
    await toggleTimeline();
    await waitForView('timeline');
    expect(await $('[data-testid="confirm-dialog"]').isExisting()).toBe(false);

    // Toggle back to the editor, erase the (still-real, restored) content again, and this
    // time confirm the delete — exercising the Confirm/hard-delete branch end-to-end.
    await toggleTimeline();
    await waitForView('editor');
    await waitForBody(SCENARIO_F_BODY, 'Scenario F: the entry did not load after the Timeline');
    await eraseEntry();
    await waitForTitle('', 'Scenario F: title did not clear on the second erase');
    await waitForBody('', 'Scenario F: body did not clear on the second erase');
    await browser.pause(700); // past the debounce, same rationale as the first erase above

    await toggleTimeline();
    await $('[data-testid="confirm-dialog"]').waitForDisplayed({ timeout: 5000 });
    await $('[data-testid="confirm-dialog-confirm-button"]').click();
    await waitForRemoved('[data-testid="confirm-dialog"]', 'The confirm dialog did not close');

    // Confirm — Timeline is now showing; the entry was hard-deleted.
    await waitForView('timeline');
  });
});
