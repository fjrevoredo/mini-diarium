import type { Editor } from '@tiptap/core';
import type { Node as ProseMirrorNode } from '@tiptap/pm/model';
import { closeHistory } from '@tiptap/pm/history';
import { TextSelection } from '@tiptap/pm/state';
import { dailyHeadings } from '../state/templates';

/**
 * Must match `MAX_DAILY_HEADINGS` and `MAX_DAILY_HEADING_CHARS` in mini-diarium-core.
 * `maxlength` counts an emoji as two or more and the core counts code points, so the text field
 * can be stricter than the core but never accepts a heading that the core refuses.
 */
export const MAX_DAILY_HEADINGS = 20;
export const MAX_DAILY_HEADING_CHARS = 200;
/** `Mod+1` to `Mod+9` insert the first nine headings. */
export const DAILY_HEADING_SHORTCUTS = 9;

const HEADING_LEVEL = 2;

/**
 * The editor is `inert` while an entry loads or the journal locks. The toolbar menu is outside
 * that area, so an insert must check it here.
 */
function canInsert(editor: Editor): boolean {
  return !editor.isDestroyed && editor.isEditable && !editor.view.dom.closest('[inert]');
}

/**
 * Inserts each text as an H2 heading with an empty paragraph below it, and puts the cursor in
 * the first of these paragraphs. Returns `false` without a change when the editor cannot be
 * edited.
 *
 * An empty top-level paragraph at the cursor is replaced. Otherwise the headings go after the
 * current top-level block, so an insert never splits or removes text.
 */
function insertHeadings(editor: Editor, texts: readonly string[]): boolean {
  if (texts.length === 0 || !canInsert(editor)) return false;
  const { state, view } = editor;
  const { schema } = state;

  const blocks: ProseMirrorNode[] = texts.flatMap((text) => [
    schema.nodes.heading.create({ level: HEADING_LEVEL }, schema.text(text)),
    schema.nodes.paragraph.create(),
  ]);

  // Depth 0 means that the selection ends between two top-level blocks: a selected image, a
  // gap cursor, or the whole document.
  const { $to } = state.selection;
  const current = $to.depth > 0 ? $to.node(1) : null;
  const end = current ? $to.after(1) : $to.pos;
  const replace = current?.type === schema.nodes.paragraph && current.content.size === 0;
  const start = replace ? $to.before(1) : end;

  const tr = state.tr.replaceWith(start, end, blocks);
  tr.setSelection(TextSelection.create(tr.doc, start + blocks[0].nodeSize + 1));
  // A new undo step: one undo removes the headings and keeps the text typed just before.
  view.dispatch(closeHistory(tr).scrollIntoView());
  // Not `commands.focus()`: it waits for an animation frame, and a closing menu takes the focus
  // back to its button when the editor does not have it yet.
  view.focus();
  return true;
}

export function insertDailyHeading(editor: Editor, text: string): boolean {
  return insertHeadings(editor, [text]);
}

export function insertAllDailyHeadings(editor: Editor, texts: readonly string[]): boolean {
  return insertHeadings(editor, texts);
}

// The mounted editor, for the keyboard shortcuts.
let activeEditor: Editor | null = null;

export function setActiveEditor(editor: Editor): void {
  activeEditor = editor;
}

/** Clears the reference only when it is still `editor`: a new editor can mount first. */
export function clearActiveEditor(editor: Editor): void {
  if (activeEditor === editor) activeEditor = null;
}

/**
 * Inserts the heading with this number (1 is the first) at the cursor of the focused editor.
 * Returns whether it inserted one.
 */
export function insertDailyHeadingByNumber(number: number): boolean {
  const text = dailyHeadings()[number - 1];
  if (!text || !activeEditor || activeEditor.isDestroyed || !activeEditor.view.hasFocus()) {
    return false;
  }
  return insertDailyHeading(activeEditor, text);
}
