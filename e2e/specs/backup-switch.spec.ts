import { connectToApp, authenticate, dismissOnboardingTour, waitForRemoved } from './helpers';

const password = 'e2e-test-password-123';
const toggle = '[data-testid="backups-auto-toggle"]';
const rows = '[data-testid="backups-section-user"] [data-testid="backups-list-item"]';
async function openBackups() {
  await $('[data-testid="header-more-menu-trigger"]').waitForClickable();
  await $('[data-testid="header-more-menu-trigger"]').click();
  await $('[data-testid="header-more-menu-preferences-item"]').click();
  await $('#pref-tab-backups').waitForClickable();
  await $('#pref-tab-backups').click();
  await $(toggle).waitForClickable();
}
async function closeBackups() {
  await browser.keys(['Escape']);
  await waitForRemoved('[data-testid="preferences-overlay"]', 'Preferences remained open');
}

describe('Per-journal backups', () => {
  it('keeps user backups on lock while disabled and allows manual backups', async () => {
    await connectToApp();
    await authenticate(password);
    await dismissOnboardingTour();
    await openBackups();
    const original = await $(toggle).isSelected();
    try {
      if (!original) {
        await $(toggle).click();
        await browser.waitUntil(async () => $(toggle).isSelected());
      }
      const create = '[data-testid="backups-create-button"]';
      await $(create).click();
      await $(create).waitForEnabled();
      const count = await $$(rows).length;
      await $(toggle).click();
      const keep = $('[data-testid="backups-keep"]');
      await keep.waitForClickable();
      await browser.waitUntil(async () => keep.isFocused(), { timeoutMsg: 'Keep lacks focus' });
      await browser.keys('Enter');
      await waitForRemoved('[data-testid="backups-keep"]', 'Keep did not dismiss the dialog');
      await closeBackups();
      await $('.ProseMirror').click();
      await browser.keys('Backup switch check');
      await browser.pause(2500);
      await $('[data-testid="lock-journal-button"]').click();
      await $('[data-testid="password-unlock-input"]').waitForDisplayed();
      await authenticate(password);
      await openBackups();
      expect(await $(toggle).isSelected()).toBe(false);
      expect(await $$(rows).length).toBe(count);
      await $(create).click();
      await browser.waitUntil(async () => (await $$(rows).length) === count + 1);
      const safetyRows = rows.replace('section-user', 'section-safety');
      const before = await $$(safetyRows).length;
      const restore = rows + ' [data-testid="backups-restore-button"]';
      await $$(restore)[0].click();
      await $('[data-testid="confirm-dialog-cancel-button"]').waitForDisplayed();
      await $('[data-testid="confirm-dialog-cancel-button"]').click();
      await waitForRemoved('[data-testid="confirm-dialog"]', 'Cancel did not close the question');
      expect(await $$(safetyRows).length).toBe(before);
      await $$(restore)[0].click();
      await $('[data-testid="confirm-dialog-confirm-button"]').waitForDisplayed();
      await $('[data-testid="confirm-dialog-confirm-button"]').click();
      await $('[data-testid="backups-restore-success"]').waitForDisplayed();
      await browser.waitUntil(async () => (await $$(safetyRows).length) === before + 1);
    } finally {
      // A failure can leave Preferences closed or the fixture locked.
      if (await $('[data-testid="password-unlock-input"]').isDisplayed())
        await authenticate(password);
      await browser.execute(async (enabled) => {
        const { invoke } = (
          window as unknown as {
            __TAURI_INTERNALS__: {
              invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
            };
          }
        ).__TAURI_INTERNALS__;
        const data = (await invoke('list_backups_unauthenticated')) as {
          journal_id: string;
          enabled: boolean;
        };
        if (data.enabled !== enabled)
          await invoke('set_user_backups_enabled', { journalId: data.journal_id, enabled });
      }, original);
    }
  });
});
