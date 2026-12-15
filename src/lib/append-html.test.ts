import { afterEach, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { appendHtml } from './append-html';
import { parseMarkdownToHtml } from './markdown';

let editor: Editor | null = null;

function append(content: string, markdown: string): string {
  editor = new Editor({
    element: document.createElement('div'),
    extensions: [StarterKit],
    content,
  });
  appendHtml(editor, parseMarkdownToHtml(markdown));
  return editor.getHTML();
}

describe('appendHtml', () => {
  afterEach(() => {
    editor?.destroy();
    editor = null;
  });

  it.each([
    ['a paragraph', '<p>old</p>'],
    ['a list', '<ul><li><p>old</p></li></ul>'],
    ['a blockquote', '<blockquote><p>old</p></blockquote>'],
    ['a code block', '<pre><code>old</code></pre>'],
    ['a horizontal rule', '<p>old</p><hr>'],
  ])('starts a new top-level block after %s and keeps the old blocks', (_name, existing) => {
    expect(append(existing, '## Health\n\nnew')).toBe(`${existing}<h2>Health</h2><p>new</p>`);
  });

  it('replaces an empty last paragraph', () => {
    expect(append('<p>old</p><p></p>', 'new')).toBe('<p>old</p><p>new</p>');
  });

  it('keeps a rule that is in the Markdown itself', () => {
    expect(append('<p>old</p>', '---\n\nnew')).toBe('<p>old</p><hr><p>new</p>');
  });

  it('puts the cursor at the end of the added text', () => {
    append('<p>old</p>', 'new');
    editor!.commands.insertContent('!');
    expect(editor!.getText()).toBe('old\n\nnew!');
  });
});
