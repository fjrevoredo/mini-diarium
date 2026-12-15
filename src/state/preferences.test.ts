import { describe, it, expect, beforeEach, vi } from 'vitest';

it('preserves multiple preference changes made in the same turn', async () => {
  localStorage.clear();
  vi.resetModules();
  const { setPreferences } = await import('./preferences');
  setPreferences({ hideTitles: true });
  setPreferences({ showTimelineTags: true });
  const saved = JSON.parse(localStorage.getItem('preferences') ?? '{}') as Record<string, unknown>;
  expect(saved.hideTitles).toBe(true);
  expect(saved.showTimelineTags).toBe(true);
});
import type { ToolbarItem } from './preferences';

// preferences.ts reads localStorage at module init via loadPreferences().
// Each test that exercises that path resets localStorage and reimports the
// module to force a fresh load. vi.resetModules() makes the dynamic import
// re-evaluate the module body.

beforeEach(() => {
  localStorage.clear();
  vi.resetModules();
});

describe('preferences — loadPreferences migration', () => {
  it('appends the new "link" key to existing toolbarItems that do not have it', async () => {
    // Simulate a user from before the link feature existed: their stored
    // toolbarItems array does not include 'link' (or any newer entry).
    const legacyToolbarItems: ToolbarItem[] = [
      { key: 'headings', enabled: true },
      { key: 'underline', enabled: true },
      { key: 'strikethrough', enabled: true },
      { key: 'textColor', enabled: true },
      { key: 'highlightColor', enabled: true },
      { key: 'blockquote', enabled: true },
      { key: 'inlineCode', enabled: true },
      { key: 'bulletList', enabled: true },
      { key: 'orderedList', enabled: true },
      { key: 'horizontalRule', enabled: true },
      { key: 'insertImage', enabled: true },
      { key: 'importMarkdown', enabled: true },
      { key: 'insertTimestamp', enabled: true },
      { key: 'textDirection', enabled: true },
      { key: 'alignment', enabled: true },
      { key: 'fontFamily', enabled: false },
      { key: 'fontSize', enabled: false },
    ];

    localStorage.setItem('preferences', JSON.stringify({ toolbarItems: legacyToolbarItems }));

    const { preferences } = await import('./preferences');

    const items = preferences().toolbarItems;
    const linkItem = items.find((i) => i.key === 'link');
    expect(linkItem).toBeDefined();
    expect(linkItem!.enabled).toBe(true);
  });

  it('appends the enabled "dailyHeadings" key to a stored list without it', async () => {
    localStorage.setItem(
      'preferences',
      JSON.stringify({ toolbarItems: [{ key: 'underline', enabled: false }] }),
    );

    const { preferences } = await import('./preferences');

    const items = preferences().toolbarItems;
    expect(items[0]).toEqual({ key: 'underline', enabled: false });
    expect(items).toContainEqual({ key: 'dailyHeadings', enabled: true });
  });

  it('preserves the user-chosen order of pre-existing toolbar items when appending new keys', async () => {
    // The user has reordered "underline" before "headings" — that custom
    // order must be retained even though new keys are appended.
    // This simulates a user who already has all keys up to 'link' but not 'insertExistingImage'.
    const reorderedToolbarItems: ToolbarItem[] = [
      { key: 'underline', enabled: true },
      { key: 'headings', enabled: false },
      { key: 'strikethrough', enabled: true },
      { key: 'textColor', enabled: true },
      { key: 'highlightColor', enabled: true },
      { key: 'blockquote', enabled: true },
      { key: 'inlineCode', enabled: true },
      { key: 'link', enabled: true },
      { key: 'bulletList', enabled: true },
      { key: 'orderedList', enabled: true },
      { key: 'horizontalRule', enabled: true },
      { key: 'insertImage', enabled: true },
      { key: 'importMarkdown', enabled: true },
      { key: 'insertTimestamp', enabled: true },
      { key: 'textDirection', enabled: true },
      { key: 'alignment', enabled: true },
      { key: 'fontFamily', enabled: false },
      { key: 'fontSize', enabled: false },
    ];

    localStorage.setItem('preferences', JSON.stringify({ toolbarItems: reorderedToolbarItems }));

    const { preferences } = await import('./preferences');

    const items = preferences().toolbarItems;
    expect(items[0].key).toBe('underline');
    expect(items[1].key).toBe('headings');
    // The new 'insertExistingImage' key is appended at the end, after all pre-existing keys
    expect(items[items.length - 1].key).toBe('insertExistingImage');
  });

  it('raises a stored autoLockTimeout below the minimum to MIN_AUTO_LOCK_TIMEOUT (TODO-0069)', async () => {
    localStorage.setItem('preferences', JSON.stringify({ autoLockTimeout: 1 }));

    const { preferences, MIN_AUTO_LOCK_TIMEOUT } = await import('./preferences');

    expect(preferences().autoLockTimeout).toBe(MIN_AUTO_LOCK_TIMEOUT);
  });

  it('leaves a stored autoLockTimeout already at or above the minimum unchanged', async () => {
    localStorage.setItem('preferences', JSON.stringify({ autoLockTimeout: 120 }));

    const { preferences } = await import('./preferences');

    expect(preferences().autoLockTimeout).toBe(120);
  });

  it('lowers a stored autoLockTimeout above the maximum to MAX_AUTO_LOCK_TIMEOUT (TODO-0069)', async () => {
    localStorage.setItem('preferences', JSON.stringify({ autoLockTimeout: 5000 }));

    const { preferences, MAX_AUTO_LOCK_TIMEOUT } = await import('./preferences');

    expect(preferences().autoLockTimeout).toBe(MAX_AUTO_LOCK_TIMEOUT);
  });

  it('uses DEFAULT_TOOLBAR_ITEMS when localStorage is empty (includes link)', async () => {
    const { preferences } = await import('./preferences');
    const items = preferences().toolbarItems;
    const linkItem = items.find((i) => i.key === 'link');
    expect(linkItem).toBeDefined();
    expect(linkItem!.enabled).toBe(true);
  });

  it('places "link" between "inlineCode" and "bulletList" in default order', async () => {
    const { DEFAULT_TOOLBAR_ITEMS } = await import('./preferences');
    const inlineCodeIdx = DEFAULT_TOOLBAR_ITEMS.findIndex((i) => i.key === 'inlineCode');
    const linkIdx = DEFAULT_TOOLBAR_ITEMS.findIndex((i) => i.key === 'link');
    const bulletListIdx = DEFAULT_TOOLBAR_ITEMS.findIndex((i) => i.key === 'bulletList');

    expect(inlineCodeIdx).toBeGreaterThanOrEqual(0);
    expect(linkIdx).toBe(inlineCodeIdx + 1);
    expect(bulletListIdx).toBe(linkIdx + 1);
  });

  it('defaults autoLockOnFocusLoss to false for a stored value that predates the field (TODO-0068)', async () => {
    localStorage.setItem('preferences', JSON.stringify({ autoLockEnabled: true }));

    const { preferences } = await import('./preferences');

    expect(preferences().autoLockOnFocusLoss).toBe(false);
  });

  it('backfills the timeline display defaults for a stored value that predates them (TODO-0072)', async () => {
    localStorage.setItem('preferences', JSON.stringify({ hideTitles: true }));

    const { preferences } = await import('./preferences');

    expect(preferences().timelineDateFormat).toBe('full');
    expect(preferences().showTimelinePreview).toBe(true);
    // The spread backfill must not clobber unrelated stored values.
    expect(preferences().hideTitles).toBe(true);
  });

  it('defaults showTimelineTags to false for a stored value that predates the field (TODO-0124)', async () => {
    localStorage.setItem('preferences', JSON.stringify({ showTimelinePreview: false }));

    const { preferences } = await import('./preferences');

    expect(preferences().showTimelineTags).toBe(false);
    expect(preferences().showTimelinePreview).toBe(false);
  });
});
