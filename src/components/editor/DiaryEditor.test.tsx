import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createSignal, flush } from 'solid-js';
import { waitFor } from '@solidjs/testing-library';
import type { Editor } from '@tiptap/core';
import DiaryEditor from './DiaryEditor';
import { renderWithI18n } from '../../test/i18n-test-utils';
import {
  loadEntryAttachments,
  removeEntryAttachmentFromList,
  resetEntryAttachmentsState,
} from '../../state/entryAttachments';

const mocks = vi.hoisted(() => ({ listEntryAttachments: vi.fn() }));
vi.mock('../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../lib/tauri')>('../../lib/tauri');
  return {
    ...actual,
    listEntryAttachments: mocks.listEntryAttachments,
    listBundledFonts: vi.fn().mockResolvedValue([]),
    listCustomFonts: vi.fn().mockResolvedValue([]),
    getFontData: vi.fn().mockResolvedValue(null),
  };
});

const WITH_REF = '<p>See <span data-attachment-ref="3"></span></p>';

describe('DiaryEditor with an attachment reference', () => {
  beforeEach(() => {
    resetEntryAttachmentsState();
    mocks.listEntryAttachments.mockResolvedValue([
      {
        id: 3,
        name: 'Report.pdf',
        mime_type: 'application/pdf',
        byte_size: 10,
        created_at: '2024-01-01T00:00:00Z',
      },
    ]);
  });

  async function mount(initial: string) {
    const [content, setContent] = createSignal(initial);
    let editor: Editor | undefined;
    const view = renderWithI18n(() => (
      <DiaryEditor content={content()} onEditorReady={(instance) => (editor = instance)} />
    ));
    await waitFor(() => expect(editor).toBeDefined());
    const ref = () => view.container.querySelector<HTMLElement>('.attachment-ref');
    return { ...view, setContent, ref, html: () => editor!.getHTML() };
  }

  it('keeps the UI reactive when another entry with a reference is opened', async () => {
    const { setContent, ref, html } = await mount('<p>First entry</p>');

    flush(() => setContent(WITH_REF));
    expect(html()).toContain('<span data-attachment-ref="3"></span>');
    await loadEntryAttachments(1);
    flush();
    expect(ref()?.textContent).toBe('📎 Report.pdf');

    // A halted reactive system ignores both of these updates.
    removeEntryAttachmentFromList(1, 3);
    flush();
    expect(ref()?.classList.contains('attachment-ref--missing')).toBe(true);
    flush(() => setContent('<p>Third entry</p>'));
    expect(html()).toContain('Third entry');
    expect(ref()).toBeNull();
  });

  it('shows a reference in the entry that is open at the start', async () => {
    const { ref } = await mount(WITH_REF);
    await loadEntryAttachments(1);
    flush();
    expect(ref()?.textContent).toBe('📎 Report.pdf');
  });

  it('stops updating a reference after its entry is replaced or the editor closes', async () => {
    const { setContent, ref, unmount } = await mount('<p>First entry</p>');
    flush(() => setContent(WITH_REF));
    await loadEntryAttachments(1);
    flush();
    const replaced = ref()!;
    flush(() => setContent('<p>Third entry</p>'));
    flush(() => setContent(`<p>Fourth</p>${WITH_REF}`));
    const open = ref()!;
    expect(open).not.toBe(replaced);
    expect(open.textContent).toBe('📎 Report.pdf');

    unmount();
    removeEntryAttachmentFromList(1, 3);
    flush();
    expect(replaced.textContent).toBe('📎 Report.pdf');
    expect(open.textContent).toBe('📎 Report.pdf');
  });
});
