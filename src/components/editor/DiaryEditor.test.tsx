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

describe('DiaryEditor undo/redo history isolation', () => {
  async function mountIsolated(initial: string) {
    const [content, setContent] = createSignal(initial);
    const [documentGeneration, setDocumentGeneration] = createSignal(1);
    const [locked, setLocked] = createSignal(false);
    const updates: string[] = [];
    let editor: Editor | undefined;
    const view = renderWithI18n(() => (
      <DiaryEditor
        content={content()}
        documentGeneration={documentGeneration()}
        locked={locked()}
        onUpdate={(html) => {
          updates.push(html);
          setContent(html);
        }}
        onEditorReady={(instance) => (editor = instance)}
      />
    ));
    await waitFor(() => expect(editor).toBeDefined());
    const switchDocument = (nextHtml: string, nextLocked = false) => {
      flush(() => {
        setLocked(nextLocked);
        setContent(nextHtml);
        setDocumentGeneration((g) => g + 1);
      });
    };
    return {
      ...view,
      editor: () => editor!,
      updates,
      setContent,
      setLocked,
      switchDocument,
      html: () => editor!.getHTML(),
    };
  }

  it('does not undo into entry A after navigating from A to B', async () => {
    const { editor, updates, switchDocument, html } = await mountIsolated('<p>Alpha</p>');
    switchDocument('<p>Bravo</p>');
    expect(html()).toBe('<p>Bravo</p>');
    expect(updates).toHaveLength(0);

    expect(editor().can().undo()).toBe(false);
    expect(editor().commands.undo()).toBe(false);
    expect(html()).toBe('<p>Bravo</p>');
    expect(updates).toHaveLength(0);

    // Local edits on B can still undo and redo within B only.
    editor().commands.insertContent(' edited');
    expect(editor().getText()).toContain('edited');
    expect(editor().commands.undo()).toBe(true);
    expect(editor().getText()).toBe('Bravo');
    expect(editor().can().undo()).toBe(false);
    expect(editor().commands.redo()).toBe(true);
    expect(editor().getText()).toContain('edited');
  });

  it('resets history even when the next entry has identical HTML', async () => {
    const { editor, updates, switchDocument, html } = await mountIsolated('<p>Initial</p>');
    editor().commands.setContent('<p>Same body</p>', { emitUpdate: true });
    expect(editor().can().undo()).toBe(true);
    updates.length = 0;

    // Entry B already has '<p>Same body</p>' — HTML is equal, generation bumps.
    switchDocument('<p>Same body</p>');
    expect(html()).toBe('<p>Same body</p>');
    expect(editor().can().undo()).toBe(false);
    expect(editor().commands.undo()).toBe(false);
    expect(updates).toHaveLength(0);
  });

  it('resets history across two blank days without triggering first-edit creation', async () => {
    const { editor, updates, switchDocument, html } = await mountIsolated('');
    editor().commands.insertContent('Draft on day 1');
    editor().commands.clearContent(true);
    expect(editor().can().undo()).toBe(true);
    updates.length = 0;

    // Navigate to blank day 2 (equal empty HTML, new generation).
    switchDocument('');
    expect(editor().can().undo()).toBe(false);
    expect(editor().commands.undo()).toBe(false);
    expect(html()).toBe('<p></p>');
    expect(updates).toHaveLength(0);
  });

  it('preserves draft undo history when parent promotes draft and syncs content without generation bump', async () => {
    const { editor, html, updates, setContent } = await mountIsolated('');
    editor().commands.insertContent('First draft');
    const draftHtml = html();
    expect(draftHtml).toContain('First draft');
    expect(updates.length).toBeGreaterThan(0);

    // Simulate the real parent draft-promotion lifecycle: after createEntry assigns a DB ID,
    // EditorPanel updates its content prop with the saved draft HTML while keeping
    // documentGeneration unchanged — DiaryEditor must NOT reset EditorState/history.
    flush(() => setContent(draftHtml));
    expect(editor().can().undo()).toBe(true);
    expect(editor().commands.undo()).toBe(true);
    expect(editor().getText()).toBe('');
    expect(editor().commands.redo()).toBe(true);
    expect(editor().getText()).toContain('First draft');
  });

  it('blocks undo on a read-only locked entry', async () => {
    const { editor, updates, setLocked, html } = await mountIsolated('<p>Original</p>');
    editor().commands.insertContent(' changed');
    const modified = html();
    updates.length = 0;
    flush(() => setLocked(true));
    expect(editor().isEditable).toBe(false);
    editor().commands.undo();
    expect(html()).toBe(modified);
    expect(updates).toHaveLength(0);
  });

  it('resets selection and history when reloading the same logical entry', async () => {
    const { editor, updates, switchDocument } = await mountIsolated('<p>Hello world</p>');
    editor().commands.setTextSelection({ from: 2, to: 7 });
    editor().commands.insertContent('X');
    expect(editor().can().undo()).toBe(true);
    updates.length = 0;

    // Reload / restore from disk bumps documentGeneration even for the same entry.
    switchDocument('<p>Hello world</p>');
    expect(editor().can().undo()).toBe(false);
    expect(editor().state.selection.empty).toBe(true);
    expect(editor().getText()).toBe('Hello world');
    expect(updates).toHaveLength(0);
  });
});
