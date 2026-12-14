import type { Editor } from '@tiptap/core';
import { Selection } from '@tiptap/pm/state';

/**
 * Calls `onUserInput` at the first key or pointer press in the window. Returns the cleanup.
 */
export function onFirstUserInput(onUserInput: () => void): () => void {
  window.addEventListener('keydown', onUserInput, true);
  window.addEventListener('pointerdown', onUserInput, true);
  return () => {
    window.removeEventListener('keydown', onUserInput, true);
    window.removeEventListener('pointerdown', onUserInput, true);
  };
}

/**
 * Puts the cursor at the end of the document and focuses the editor immediately.
 *
 * TipTap's `commands.focus('end')` is not usable here: it moves the DOM focus one more animation
 * frame later. On a busy machine that frame can come more than a second late, when the user already
 * types in the title, and the rest of the title then goes into the body.
 */
export function focusEditorEnd(editor: Editor): void {
  const { state, view } = editor;
  view.dispatch(state.tr.setSelection(Selection.atEnd(state.doc)));
  view.focus();
  editor.commands.scrollIntoView();
}
