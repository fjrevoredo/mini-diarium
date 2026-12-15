import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { AllSelection, NodeSelection } from '@tiptap/pm/state';
import { GapCursor } from '@tiptap/pm/gapcursor';
import { AlignableImage } from '../components/editor/extensions/AlignableImage';
import {
  clearActiveEditor,
  insertAllDailyHeadings,
  insertDailyHeading,
  insertDailyHeadingByNumber,
  setActiveEditor,
} from './daily-headings';
import { loadDailyHeadings, resetTemplatesState } from '../state/templates';

const mocks = vi.hoisted(() => ({ getDailyHeadings: vi.fn() }));
vi.mock('./tauri', async () => ({
  ...(await vi.importActual<typeof import('./tauri')>('./tauri')),
  getDailyHeadings: mocks.getDailyHeadings,
}));

const editors: Editor[] = [];
let host: HTMLElement;

function makeEditor(content: string, editable = true): Editor {
  const editor = new Editor({
    element: host.appendChild(document.createElement('div')),
    extensions: [
      // The trailing paragraph that the editor adds by itself would hide the result here.
      StarterKit.configure({ trailingNode: false }),
      AlignableImage.configure({ allowBase64: true, inline: false }),
    ],
    content,
    editable,
  });
  editors.push(editor);
  return editor;
}

/** Puts the cursor (or a selection) at the text `needle`. */
function selectText(editor: Editor, needle: string, length = 0): void {
  let found = -1;
  editor.state.doc.descendants((node, pos) => {
    if (found < 0 && node.isText && node.text!.includes(needle)) {
      found = pos + node.text!.indexOf(needle);
    }
  });
  expect(found).toBeGreaterThanOrEqual(0);
  editor.commands.setTextSelection({ from: found, to: found + length });
}

/** Marks the cursor position, to check where the user would type next. */
function typeHere(editor: Editor): string {
  editor.view.dispatch(editor.state.tr.insertText('|'));
  return editor.getHTML();
}

// jsdom has no layout, and ProseMirror measures text to scroll to the cursor.
beforeAll(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});
afterAll(() => {
  Reflect.deleteProperty(Range.prototype, 'getClientRects');
  Reflect.deleteProperty(Range.prototype, 'getBoundingClientRect');
});

beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'));
});

afterEach(() => {
  editors.splice(0).forEach((editor) => editor.destroy());
  host.remove();
  resetTemplatesState();
});

describe('insertDailyHeading', () => {
  it('replaces the empty paragraph of an empty document', () => {
    const editor = makeEditor('');
    expect(insertDailyHeading(editor, 'Health')).toBe(true);
    expect(typeHere(editor)).toBe('<h2>Health</h2><p>|</p>');
  });

  it('replaces an empty paragraph between two blocks', () => {
    const editor = makeEditor('<p>a</p><p></p><p>b</p>');
    editor.commands.setTextSelection(4);
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe('<p>a</p><h2>Health</h2><p>|</p><p>b</p>');
  });

  it('goes after the paragraph and does not split it', () => {
    const editor = makeEditor('<p>before after</p><p>next</p>');
    selectText(editor, 'after');
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe('<p>before after</p><h2>Health</h2><p>|</p><p>next</p>');
  });

  it.each([
    ['a list', '<ul><li><p>one</p></li><li><p>two</p></li></ul>'],
    ['a blockquote', '<blockquote><p>one</p><p>two</p></blockquote>'],
    ['a code block', '<pre><code>one two</code></pre>'],
    ['a heading', '<h2>one</h2>'],
  ])('goes after %s that contains the cursor', (_name, block) => {
    const editor = makeEditor(`${block}<p>next</p>`);
    selectText(editor, 'one');
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe(`${block}<h2>Health</h2><p>|</p><p>next</p>`);
  });

  it('keeps an empty paragraph that is inside a list', () => {
    const list = '<ul><li><p>one</p></li><li><p></p></li></ul>';
    const editor = makeEditor(list);
    selectText(editor, 'one');
    editor.commands.setTextSelection(editor.state.doc.content.size - 3);
    expect(editor.state.selection.$from.parent.content.size).toBe(0);
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe(`${list}<h2>Health</h2><p>|</p>`);
  });

  it('keeps selected text', () => {
    const editor = makeEditor('<p>keep this</p><p>and this</p>');
    selectText(editor, 'keep', 4);
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe('<p>keep this</p><h2>Health</h2><p>|</p><p>and this</p>');
  });

  it('keeps the whole document when all of it is selected', () => {
    const editor = makeEditor('<p>a</p><p>b</p>');
    editor.view.dispatch(editor.state.tr.setSelection(new AllSelection(editor.state.doc)));
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe('<p>a</p><p>b</p><h2>Health</h2><p>|</p>');
  });

  it('keeps a selected image and goes after it', () => {
    const editor = makeEditor('<img src="data:image/png;base64,AA=="><p>next</p>');
    editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, 0)));
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toMatch(
      /^<figure[^>]*><img [^>]+><\/figure><h2>Health<\/h2><p>\|<\/p><p>next<\/p>$/,
    );
  });

  it('inserts at a gap cursor', () => {
    const editor = makeEditor('<hr><p>next</p>');
    editor.view.dispatch(editor.state.tr.setSelection(new GapCursor(editor.state.doc.resolve(0))));
    insertDailyHeading(editor, 'Health');
    expect(typeHere(editor)).toBe('<h2>Health</h2><p>|</p><hr><p>next</p>');
  });

  it('inserts markup as plain text', () => {
    const editor = makeEditor('');
    insertDailyHeading(editor, '<b>bold</b> & **x**');
    expect(editor.state.doc.firstChild!.textContent).toBe('<b>bold</b> & **x**');
    expect(editor.getHTML()).toContain('&lt;b&gt;bold&lt;/b&gt; &amp; **x**');
  });

  it('is one undo step, also directly after typing', () => {
    const editor = makeEditor('<p></p>');
    editor.view.dispatch(editor.state.tr.insertText('typed'));
    insertDailyHeading(editor, 'Health');
    editor.commands.undo();
    expect(editor.getHTML()).toBe('<p>typed</p>');
  });

  it('gives the editor the focus before it returns', () => {
    const editor = makeEditor('');
    const button = host.appendChild(document.createElement('button'));
    button.focus();
    insertDailyHeading(editor, 'Health');
    expect(editor.view.hasFocus()).toBe(true);
  });

  it('changes nothing in a read-only, inert, or destroyed editor', () => {
    const readOnly = makeEditor('<p>x</p>', false);
    expect(insertDailyHeading(readOnly, 'Health')).toBe(false);
    expect(readOnly.getHTML()).toBe('<p>x</p>');

    const inert = makeEditor('<p>x</p>');
    host.setAttribute('inert', '');
    expect(insertDailyHeading(inert, 'Health')).toBe(false);
    expect(inert.getHTML()).toBe('<p>x</p>');
    host.removeAttribute('inert');

    inert.destroy();
    expect(insertDailyHeading(inert, 'Health')).toBe(false);
  });
});

describe('insertAllDailyHeadings', () => {
  it('inserts all headings in order with the cursor below the first', () => {
    const editor = makeEditor('<p>a</p>');
    insertAllDailyHeadings(editor, ['Private', 'Health', 'Private']);
    expect(typeHere(editor)).toBe(
      '<p>a</p><h2>Private</h2><p>|</p><h2>Health</h2><p></p><h2>Private</h2><p></p>',
    );
  });

  it('is one undo step', () => {
    const editor = makeEditor('<p>a</p>');
    insertAllDailyHeadings(editor, ['Private', 'Health']);
    editor.commands.undo();
    expect(editor.getHTML()).toBe('<p>a</p>');
  });

  it('does nothing with an empty list', () => {
    expect(insertAllDailyHeadings(makeEditor(''), [])).toBe(false);
  });
});

describe('insertDailyHeadingByNumber', () => {
  beforeEach(async () => {
    mocks.getDailyHeadings.mockResolvedValue(['Private', 'Health']);
    await loadDailyHeadings();
  });

  it('inserts the heading with this number into the focused editor', () => {
    const editor = makeEditor('');
    setActiveEditor(editor);
    editor.view.focus();
    expect(insertDailyHeadingByNumber(2)).toBe(true);
    expect(editor.getHTML()).toBe('<h2>Health</h2><p></p>');
    expect(insertDailyHeadingByNumber(3)).toBe(false);
  });

  it('does nothing when another field has the focus', () => {
    const editor = makeEditor('');
    setActiveEditor(editor);
    host.appendChild(document.createElement('input')).focus();
    expect(insertDailyHeadingByNumber(1)).toBe(false);
    expect(editor.getHTML()).toBe('<p></p>');
  });

  it('keeps the new editor when an old one is cleared late', () => {
    const old = makeEditor('');
    const current = makeEditor('');
    setActiveEditor(old);
    setActiveEditor(current);
    clearActiveEditor(old);
    current.view.focus();
    expect(insertDailyHeadingByNumber(1)).toBe(true);

    clearActiveEditor(current);
    expect(insertDailyHeadingByNumber(1)).toBe(false);
  });
});
