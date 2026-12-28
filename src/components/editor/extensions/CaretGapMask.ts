import { Extension } from '@tiptap/core';
import { Plugin, PluginKey, type PluginSpec } from '@tiptap/pm/state';

// prosemirror-state can resolve its own copy of prosemirror-view, whose EditorView type is not
// assignable to the one of @tiptap/pm/view. Take the type that the plugin gets.
type EditorView = Parameters<NonNullable<PluginSpec<unknown>['view']>>[0];

const MASK_WIDTH = 4;

/**
 * True for WKWebView (macOS) and WebKitGTK (Linux). Both freeze the engine token at 605.
 * Blink (WebView2) and jsdom report AppleWebKit/537.36.
 */
export function isWebKitEngine(userAgent: string): boolean {
  const version = /AppleWebKit\/(\d+)/.exec(userAgent);
  return version !== null && Number(version[1]) >= 600;
}

export type Box = Pick<DOMRect, 'left' | 'right' | 'top' | 'bottom'>;

/**
 * The empty strip above the caret, up to the text of the line above, or null when there is none.
 * `leaves` are the boxes of text, line breaks and pictures: WebKit starts the caret at the lowest
 * one of the line above. `inlines` are the boxes of the elements around them. The strip never
 * covers a box that is in its own column, such as the padding of inline code.
 * `blockTop` is the top of the block with the caret.
 */
export function caretGap(
  caret: Box,
  leaves: Box[],
  inlines: Box[],
  blockTop = 0,
): { top: number; height: number } | null {
  const middle = (caret.top + caret.bottom) / 2;
  const nextToCaret = (box: Box) =>
    box.right > caret.left - MASK_WIDTH / 2 && box.left < caret.left + MASK_WIDTH / 2;
  const isAbove = (box: Box) => box.bottom <= middle;
  const isOnCaretLine = (box: Box) => !isAbove(box) && box.top < middle;

  const lineAbove = Math.max(-Infinity, ...leaves.filter(isAbove).map((box) => box.bottom));
  const paddingAbove = inlines.filter(
    (box) => isAbove(box) && box.bottom > lineAbove && nextToCaret(box),
  );
  const atCaret = [...leaves, ...inlines].filter((box) => isOnCaretLine(box) && nextToCaret(box));

  // WebKit truncates the start of the caret to a full CSS pixel from the top of the block
  // (computeCaretRectForLinePosition). Without this, a row of the caret stays visible above the
  // strip. The small addition absorbs the float error of the client rects.
  const caretStart = blockTop + Math.floor(lineAbove - blockTop + 0.01);
  const top = Math.max(caretStart, ...paddingAbove.map((box) => box.bottom));
  const bottom = Math.min(caret.top, ...atCaret.map((box) => box.top));
  return Number.isFinite(top) && bottom > top ? { top, height: bottom - top } : null;
}

/**
 * Boxes near the caret. The walk goes from the caret to the line above and to the line below,
 * and not through the complete block, because this runs on each keystroke.
 */
function boxesAroundCaret(block: Element, start: Node, caret: Box) {
  const leaves: Box[] = [];
  const inlines: Box[] = [];
  const seen = new Set<Element>();
  const range = document.createRange();
  const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);

  const read = (node: Node): Box[] => {
    if (node instanceof Element && node.firstChild) return [];
    if (!(node instanceof Element)) range.selectNodeContents(node);
    const rects = Array.from((node instanceof Element ? node : range).getClientRects());
    for (const rect of rects) leaves.push(rect);
    for (let el = node.parentElement; el && el !== block && !seen.has(el); el = el.parentElement) {
      seen.add(el);
      for (const rect of el.getClientRects()) inlines.push(rect);
    }
    return rects;
  };

  const middle = (caret.top + caret.bottom) / 2;
  let above: Box | undefined;
  walker.currentNode = start;
  for (let node: Node | null = start; node && node !== block; node = walker.previousNode()) {
    const rects = read(node);
    // The complete line above is known when a node ends above that line.
    const known = above;
    if (known && rects.length > 0 && rects.every((r) => r.bottom <= known.top)) break;
    for (const r of rects) {
      if (r.bottom <= middle && (!above || r.bottom > above.bottom)) above = r;
    }
  }
  walker.currentNode = start;
  while (walker.nextNode()) {
    const rects = read(walker.currentNode);
    if (rects.length > 0 && rects.every((r) => r.top >= caret.bottom)) break;
  }
  return { leaves, inlines };
}

class CaretGapMaskView {
  private readonly mask = document.createElement('div');
  private readonly reposition = () => this.update();
  private readonly resizeObserver = new ResizeObserver(this.reposition);
  private readonly listeners = new AbortController();
  private observedBlock: Element | null = null;

  constructor(private readonly view: EditorView) {
    this.mask.className = 'caret-gap-mask';
    this.mask.setAttribute('aria-hidden', 'true');
    this.mask.style.width = `${MASK_WIDTH}px`;
    this.mask.hidden = true;
    this.resizeObserver.observe(view.dom);
    const { signal } = this.listeners;
    for (const event of ['focus', 'blur', 'compositionstart']) {
      view.dom.addEventListener(event, this.reposition, { signal });
    }
    // ProseMirror reads the committed text in a microtask. Before that, its positions can be
    // outside the text in the DOM, and coordsAtPos throws.
    const afterFlush = () => queueMicrotask(() => !signal.aborted && this.update());
    view.dom.addEventListener('compositionend', afterFlush, { signal });
    // A picture can move the text without a new size of the editor, which has a minimum height.
    view.dom.addEventListener('load', this.reposition, { capture: true, signal });
    document.fonts.addEventListener('loadingdone', this.reposition, { signal });
  }

  update() {
    const { view, mask } = this;
    const container = view.dom.parentElement;
    const block = this.caretBlock();
    this.observeBlock(block);
    const strip = block && this.measure(block);
    mask.hidden = !strip;
    if (!container || !block || !strip) return;

    if (mask.parentElement !== container) container.append(mask);
    const origin = container.getBoundingClientRect();
    mask.style.left = `${strip.left - origin.left}px`;
    mask.style.top = `${strip.top - origin.top}px`;
    mask.style.height = `${strip.height}px`;
    mask.classList.toggle('caret-gap-mask--code', block.tagName === 'PRE');
  }

  /** The block with the native caret, or null when WebKit shows none. */
  private caretBlock(): Element | null {
    const { view } = this;
    const { selection } = view.state;
    // ProseMirror does not know the caret position during a composition.
    if (!view.editable || !view.hasFocus() || view.composing) return null;
    if (!selection.empty || !selection.$head.parent.inlineContent) return null;
    const block = view.nodeDOM(selection.$head.before());
    return block instanceof Element ? block : null;
  }

  private measure(block: Element) {
    const { head } = this.view.state.selection;
    const caret = this.view.coordsAtPos(head);
    const { node, offset } = this.view.domAtPos(head);
    const start = node.childNodes[offset] ?? node.lastChild ?? node;
    const { leaves, inlines } = boxesAroundCaret(block, start, caret);
    const gap = caretGap(caret, leaves, inlines, block.getBoundingClientRect().top);
    return gap && { ...gap, left: caret.left - MASK_WIDTH / 2 };
  }

  /** The block gets a new size when the font size changes, but the editor often does not. */
  private observeBlock(block: Element | null) {
    if (block === this.observedBlock) return;
    if (this.observedBlock) this.resizeObserver.unobserve(this.observedBlock);
    if (block) this.resizeObserver.observe(block);
    this.observedBlock = block;
  }

  destroy() {
    this.resizeObserver.disconnect();
    this.listeners.abort();
    this.mask.remove();
  }
}

/**
 * WebKit paints the caret from the bottom of the text on the line above, so on every line
 * after the first the caret also fills the line-height gap. No CSS property changes that.
 * See https://bugs.webkit.org/show_bug.cgi?id=249621.
 * This extension covers the gap at the caret with the background color. The native caret
 * stays in use. During IME composition the cover is off and the caret is tall.
 */
export const CaretGapMask = Extension.create({
  name: 'caretGapMask',

  addProseMirrorPlugins() {
    if (!isWebKitEngine(navigator.userAgent)) return [];
    return [
      new Plugin({
        key: new PluginKey('caretGapMask'),
        view: (view) => new CaretGapMaskView(view),
      }),
    ];
  },
});
