import type { Editor } from '@tiptap/core';

/**
 * Adds `html` as new top-level blocks at the end of the document and puts the cursor after them.
 *
 * `focus('end').insertContent(html)` is not usable here: the cursor goes into the last list item
 * or quote, so the new blocks become part of it, and a last block that can only be selected (a
 * horizontal rule, an image) is replaced.
 *
 * An empty last paragraph is replaced, so that it does not become a blank line between the old
 * and the new text. TipTap keeps such a paragraph after a list or an image.
 */
export function appendHtml(editor: Editor, html: string): void {
  const { doc } = editor.state;
  const to = doc.content.size;
  const last = doc.lastChild;
  const isEmptyParagraph = last?.type.name === 'paragraph' && last.content.size === 0;
  const from = isEmptyParagraph ? to - last.nodeSize : to;
  editor.chain().insertContentAt({ from, to }, html).focus('end').run();
}
