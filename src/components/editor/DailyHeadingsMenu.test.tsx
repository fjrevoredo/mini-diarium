import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import { loadDailyHeadings, resetTemplatesState } from '../../state/templates';
import {
  isAnyOverlayOpen,
  isDailyHeadingsMenuOpen,
  isPreferencesOpen,
  resetUiState,
  setIsDailyHeadingsMenuOpen,
} from '../../state/ui';
import EditorToolbar from './EditorToolbar';

const mocks = vi.hoisted(() => ({ getDailyHeadings: vi.fn<() => Promise<string[]>>() }));
vi.mock('../../lib/tauri', async () => ({
  ...(await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri')),
  getDailyHeadings: mocks.getDailyHeadings,
  listBundledFonts: vi.fn().mockResolvedValue([]),
  listCustomFonts: vi.fn().mockResolvedValue([]),
}));

let editor: Editor;
let host: HTMLElement;

beforeEach(() => {
  // jsdom has no layout, and Kobalte scrolls the trigger into view.
  Element.prototype.scrollIntoView = vi.fn();
  resetUiState();
  host = document.body.appendChild(document.createElement('div'));
  editor = new Editor({
    element: host,
    extensions: [StarterKit.configure({ trailingNode: false })],
    content: '<p>text</p>',
  });
});

afterEach(() => {
  Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
  editor.destroy();
  host.remove();
  resetTemplatesState();
  resetUiState();
});

async function renderToolbar(headings: string[], locked = false) {
  mocks.getDailyHeadings.mockResolvedValue(headings);
  await loadDailyHeadings();
  return renderWithI18n(() => <EditorToolbar editor={editor} locked={locked} />);
}

async function openMenu() {
  fireEvent.keyDown(screen.getByTestId('daily-headings-button'), { key: 'Enter' });
  await waitFor(() => expect(isDailyHeadingsMenuOpen()).toBe(true));
}

const select = (element: HTMLElement) => fireEvent.keyDown(element, { key: 'Enter' });

describe('daily headings menu', () => {
  it('inserts the selected heading and closes', async () => {
    await renderToolbar(['Private', 'Health']);
    await openMenu();
    expect(isAnyOverlayOpen()).toBe(true);

    const items = await waitFor(() => screen.getAllByTestId('daily-headings-item'));
    expect(items.map((item) => item.textContent)).toEqual(['PrivateCtrl+1', 'HealthCtrl+2']);
    select(items[1]);

    await waitFor(() => expect(isDailyHeadingsMenuOpen()).toBe(false));
    expect(editor.getHTML()).toBe('<p>text</p><h2>Health</h2><p></p>');
  });

  it('inserts all headings in order', async () => {
    await renderToolbar(['Private', 'Health']);
    await openMenu();
    select(await waitFor(() => screen.getByTestId('daily-headings-insert-all')));

    await waitFor(() =>
      expect(editor.getHTML()).toBe('<p>text</p><h2>Private</h2><p></p><h2>Health</h2><p></p>'),
    );
  });

  it.each([
    ['daily-headings-item', 'Enter'],
    ['daily-headings-item', ' '],
    ['daily-headings-insert-all', 'Enter'],
  ])('does not pass the key that selects %s (%j) on to the editor', async (testId, key) => {
    await renderToolbar(['Private']);
    await openMenu();
    const item = await waitFor(() => screen.getByTestId(testId));
    const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
    item.dispatchEvent(event);
    expect(editor.getHTML()).toBe('<p>text</p><h2>Private</h2><p></p>');
    expect(event.defaultPrevented).toBe(true);
  });

  it('shows a shortcut only for the first nine headings', async () => {
    await renderToolbar(Array.from({ length: 10 }, (_, i) => `H${i}`));
    await openMenu();
    const items = await waitFor(() => screen.getAllByTestId('daily-headings-item'));
    expect(items[8].textContent).toBe('H8Ctrl+9');
    expect(items[9].textContent).toBe('H9');
  });

  it('offers the Preferences when the list is empty', async () => {
    await renderToolbar([]);
    await openMenu();
    const setUp = await waitFor(() => screen.getByTestId('daily-headings-set-up'));
    expect(screen.queryByTestId('daily-headings-insert-all')).toBeNull();
    select(setUp);

    await waitFor(() => expect(isPreferencesOpen()).toBe(true));
    expect(editor.getHTML()).toBe('<p>text</p>');
  });

  it('cannot be opened for a locked entry, also with the keyboard', async () => {
    await renderToolbar(['Private'], true);
    const button = screen.getByTestId('daily-headings-button');
    expect(button).toBeDisabled();
    fireEvent.keyDown(button, { key: 'Enter' });
    expect(isDailyHeadingsMenuOpen()).toBe(false);
  });

  it('clears the open state when the toolbar unmounts', async () => {
    const { unmount } = await renderToolbar(['Private']);
    setIsDailyHeadingsMenuOpen(true);
    unmount();
    expect(isDailyHeadingsMenuOpen()).toBe(false);
  });
});
