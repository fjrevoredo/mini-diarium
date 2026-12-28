import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { CaretGapMask, caretGap, isWebKitEngine } from './CaretGapMask';

const WEBKIT = 'Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const WEBKIT_GTK =
  'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15';
const BLINK = 'Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0';

const box = (top: number, bottom: number, left = 0, right = 200) => ({ top, bottom, left, right });
const caretAt = (top: number, bottom: number, x = 100) => box(top, bottom, x, x);

describe('isWebKitEngine', () => {
  it('accepts WebKit and rejects Blink and unknown engines', () => {
    expect(isWebKitEngine(WEBKIT)).toBe(true);
    expect(isWebKitEngine(WEBKIT_GTK)).toBe(true);
    expect(isWebKitEngine(BLINK)).toBe(false);
    expect(isWebKitEngine('Gecko/20100101 Firefox/140.0')).toBe(false);
  });
});

describe('caretGap', () => {
  const above = box(20, 38);

  it('returns null on the first line and when the lines touch', () => {
    expect(caretGap(caretAt(20, 38), [above, box(48, 66)], [])).toBeNull();
    expect(caretGap(caretAt(38, 56), [above, box(38, 56)], [])).toBeNull();
  });

  it('covers the space below the nearest line above, also when that line is shorter', () => {
    const lines = [above, box(48, 66, 0, 10), box(76, 94)];
    expect(caretGap(caretAt(76, 94), lines, [])).toEqual({ top: 66, height: 10 });
  });

  it('starts at a full CSS pixel, as the caret of WebKit does', () => {
    const lines = [box(20, 38.7), box(48, 66)];
    // The box of a link or highlight ends with its text, so it does not move the start.
    const link = [box(20, 38.7)];
    expect(caretGap(caretAt(48, 66), lines, link)).toEqual({ top: 38, height: 10 });
    // The full pixels count from the top of the block: 10.5 + 28 = 38.5.
    expect(caretGap(caretAt(48, 66), lines, link, 10.5)).toEqual({ top: 38.5, height: 9.5 });
  });

  it('does not cover the padding of inline code above or around the caret', () => {
    const leaves = [above, box(48, 66)];
    expect(caretGap(caretAt(48, 66), leaves, [box(18, 40)])).toEqual({ top: 40, height: 8 });
    expect(caretGap(caretAt(48, 66), leaves, [box(46, 68)])).toEqual({ top: 38, height: 8 });
  });

  it('stops at larger text only when it is next to the caret', () => {
    const small = box(62, 80, 50, 200);
    expect(caretGap(caretAt(62, 80, 50), [above, box(50, 83, 0, 50), small], [])).toEqual({
      top: 38,
      height: 12,
    });
    expect(caretGap(caretAt(62, 80), [above, box(50, 83, 0, 50), small], [])).toEqual({
      top: 38,
      height: 24,
    });
  });
});

describe('CaretGapMask', () => {
  // jsdom has no layout: each text node or line break gets a box from this table.
  let layout: Record<string, ReturnType<typeof box>>;
  let host: HTMLDivElement;
  let editor: Editor | undefined;
  let caret: ReturnType<typeof box>;
  let resize: () => void;
  const observed = new Set<Element>();

  const createEditor = (userAgent = WEBKIT, content = '<p>one<br>two</p>') => {
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(userAgent);
    editor = new Editor({ element: host, extensions: [StarterKit, CaretGapMask], content });
    vi.spyOn(editor.view, 'coordsAtPos').mockImplementation(() => ({
      ...caret,
      left: 100,
      right: 100,
    }));
    vi.spyOn(editor.view, 'hasFocus').mockReturnValue(true);
    editor.commands.setTextSelection(6);
    return editor;
  };
  const mask = () => host.querySelector<HTMLElement>('.caret-gap-mask');

  beforeEach(() => {
    host = document.createElement('div');
    host.getBoundingClientRect = () => new DOMRect(5, 7, 300, 300);
    document.body.append(host);
    layout = { one: box(20, 38), two: box(48, 66), three: box(76, 94) };
    caret = layout.two;
    observed.clear();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(callback: () => void) {
          resize = callback;
        }
        observe(el: Element) {
          observed.add(el);
        }
        unobserve(el: Element) {
          observed.delete(el);
        }
        disconnect() {
          observed.clear();
        }
      },
    );
    Object.defineProperty(document, 'fonts', { configurable: true, value: new EventTarget() });
    Range.prototype.getClientRects = function (this: Range) {
      const rect = layout[this.toString()];
      return (rect ? [rect] : []) as unknown as ReturnType<Range['getClientRects']>;
    };
  });

  afterEach(() => {
    editor?.destroy();
    editor = undefined;
    host.remove();
    Reflect.deleteProperty(document, 'fonts');
    Reflect.deleteProperty(Range.prototype, 'getClientRects');
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('does nothing on Blink', () => {
    createEditor(BLINK);
    expect(mask()).toBeNull();
  });

  it('covers the gap at the caret, outside the editable content', () => {
    const instance = createEditor();
    expect(mask()!.hidden).toBe(false);
    // Relative to the container, which is at 5, 7.
    expect(mask()!.style).toMatchObject({ left: '93px', top: '31px', height: '10px' });
    expect(instance.view.dom.contains(mask())).toBe(false);
    expect(instance.getHTML()).toBe('<p>one<br>two</p>');
  });

  it('measures from the line directly above', () => {
    caret = layout.three;
    const instance = createEditor(WEBKIT, '<p>one<br>two<br>three</p>');
    instance.commands.setTextSelection(10);
    expect(mask()!.style.top).toBe('59px');
  });

  it('uses the background of a code block', () => {
    const instance = createEditor(WEBKIT, '<pre><code>two</code></pre><p>one<br>two</p>');
    instance.commands.setTextSelection(11);
    expect(mask()!.hidden).toBe(false);
    expect(mask()!.classList).not.toContain('caret-gap-mask--code');
    layout['one\ntwo'] = layout.one;
    instance.commands.setContent('<pre><code>one\ntwo</code></pre>');
    instance.commands.setTextSelection(6);
    expect(mask()!.classList).toContain('caret-gap-mask--code');
  });

  it('is hidden when WebKit shows no caret', () => {
    const instance = createEditor();
    instance.commands.setTextSelection({ from: 1, to: 6 });
    expect(mask()!.hidden).toBe(true);

    instance.commands.setTextSelection(6);
    expect(mask()!.hidden).toBe(false);
    instance.setEditable(false, false);
    expect(mask()!.hidden).toBe(true);

    instance.setEditable(true, false);
    expect(mask()!.hidden).toBe(false);
    vi.mocked(instance.view.hasFocus).mockReturnValue(false);
    instance.view.dom.dispatchEvent(new FocusEvent('blur'));
    expect(mask()!.hidden).toBe(true);
    vi.mocked(instance.view.hasFocus).mockReturnValue(true);
    instance.view.dom.dispatchEvent(new FocusEvent('focus'));
    expect(mask()!.hidden).toBe(false);
  });

  it('is hidden during IME composition', async () => {
    const instance = createEditor();
    const composing = vi.spyOn(instance.view, 'composing', 'get').mockReturnValue(true);
    instance.view.dom.dispatchEvent(new CompositionEvent('compositionstart'));
    expect(mask()!.hidden).toBe(true);
    composing.mockReturnValue(false);
    instance.view.dom.dispatchEvent(new CompositionEvent('compositionend'));
    await Promise.resolve();
    expect(mask()!.hidden).toBe(false);
  });

  it('measures after ProseMirror has read the text of a composition', async () => {
    const instance = createEditor();
    const coords = vi.mocked(instance.view.coordsAtPos);
    coords.mockClear();
    instance.view.dom.dispatchEvent(new CompositionEvent('compositionend'));
    expect(coords).not.toHaveBeenCalled();
    await Promise.resolve();
    expect(coords).toHaveBeenCalledOnce();

    instance.view.dom.dispatchEvent(new CompositionEvent('compositionend'));
    instance.destroy();
    await Promise.resolve();
    expect(coords).toHaveBeenCalledOnce();
  });

  it('follows layout changes without a transaction', () => {
    const instance = createEditor();
    const block = instance.view.dom.querySelector('p')!;
    expect(observed).toEqual(new Set([instance.view.dom, block]));
    const triggers = [
      () => resize(),
      () => block.dispatchEvent(new Event('load')),
      () => document.fonts.dispatchEvent(new Event('loadingdone')),
    ];
    triggers.forEach((trigger, i) => {
      caret = layout.two = box(50 + i, 68 + i);
      trigger();
      expect(mask()!.style.height).toBe(`${12 + i}px`);
    });
  });

  it('goes away with the editor and stops listening', () => {
    const instance = createEditor();
    const coords = vi.mocked(instance.view.coordsAtPos);
    const { dom } = instance.view;
    instance.destroy();
    expect(mask()).toBeNull();
    expect(observed.size).toBe(0);
    coords.mockClear();
    document.fonts.dispatchEvent(new Event('loadingdone'));
    dom.dispatchEvent(new Event('load'));
    expect(coords).not.toHaveBeenCalled();
  });
});
