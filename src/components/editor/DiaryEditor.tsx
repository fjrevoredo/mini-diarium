import {
  createEffect,
  createMemo,
  getOwner,
  onCleanup,
  onSettled,
  createSignal,
  Show,
  untrack,
} from 'solid-js';
import { createAsyncValue } from '../../lib/createAsyncValue';
import { clearActiveEditor, setActiveEditor } from '../../lib/daily-headings';
import { Editor, Extension, createDocument } from '@tiptap/core';
import { EditorState, Plugin, PluginKey } from '@tiptap/pm/state';
import StarterKit from '@tiptap/starter-kit';
import Placeholder from '@tiptap/extension-placeholder';
import Highlight from '@tiptap/extension-highlight';
import { TextStyle } from '@tiptap/extension-text-style';
import { FontFamily } from '@tiptap/extension-text-style/font-family';
import { FontSize } from '@tiptap/extension-text-style/font-size';
import Color from '@tiptap/extension-color';
import TextAlign from '@tiptap/extension-text-align';
import EditorToolbar from './EditorToolbar';
import { isDocumentChange } from './editorUpdateGuard';
import { AlignableImage } from './extensions/AlignableImage';
import { BidiExtension } from './extensions/BidiExtension';
import { CaretGapMask } from './extensions/CaretGapMask';
import { TimestampMark } from './extensions/TimestampMark';
import { AttachmentRef } from './extensions/AttachmentRef';
import {
  LinkWithDialog,
  handleEditorLinkClick,
  getLinkOpenShortcutLabel,
} from './extensions/LinkWithDialog';
import { FloatingTooltip } from '../ui/FloatingTooltip';
import { preferences } from '../../state/preferences';
import { readFileBytes, getFontData } from '../../lib/tauri';
import { customFontsVersion } from '../../state/fonts';
import { extractFontFamiliesFromHtml } from '../../lib/font-utils';
import type { EntryMetadata } from '../../lib/tauri';
import { extractImageSourcesFromHtml, htmlHasImages } from '../../lib/image-drag';
import { useI18n } from '../../i18n';
import ImagePickerOverlay from '../overlays/ImagePickerOverlay';
import { isImagePickerOpen, setIsImagePickerOpen } from '../../state/ui';
import { editorDraining, editorSession } from '../../state/editorSession';
import { isInputFrozen } from '../../lib/input-freeze';

/** Escapes a string for safe use as a CSS quoted value (e.g. inside font-family: "..."). */
function cssString(value: string): string {
  return `"${value.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;
}

interface DiaryEditorProps {
  content: string;
  /**
   * Monotonic logical-document generation owned by EditorPanel. Bumped on every
   * entry load, switch, clear, reload, or restore — independent of HTML equality
   * and database ID assignment (draft promotion keeps the same generation).
   */
  documentGeneration?: number;
  onUpdate?: (content: string) => void;
  /** Called after a programmatic setContent so EditorPanel can update editorIsEmpty. */
  onSetContent?: (isEmpty: boolean) => void;
  placeholder?: string;
  onEditorReady?: (editor: Editor) => void;
  spellCheck?: boolean;
  onImportMarkdown?: () => void;
  entryMetadata?: EntryMetadata | null;
  onEntryMetadataChange?: (meta: EntryMetadata | null) => void;
  /** When true the editor is read-only (per-entry lock, TODO-0071). */
  locked?: boolean;
}

// Core: resize a data URL via canvas and insert at the current cursor position.
async function resizeAndEmbedDataUrl(
  dataUrl: string,
  mimeHint: string,
  editor: Editor,
  isStillCurrent: () => boolean,
): Promise<void> {
  if (!isStillCurrent()) return;
  const MAX = 1200; // max dimension in px — caps large photos before base64 embedding
  const resized = await new Promise<string>((resolve, reject) => {
    const img = new window.Image();
    img.onload = () => {
      let w = img.width,
        h = img.height;
      if (w > MAX || h > MAX) {
        if (w >= h) {
          h = Math.round((h * MAX) / w);
          w = MAX;
        } else {
          w = Math.round((w * MAX) / h);
          h = MAX;
        }
      }
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      canvas.getContext('2d')!.drawImage(img, 0, 0, w, h);
      const useJpeg = mimeHint === 'image/jpeg' || mimeHint === 'image/webp';
      resolve(canvas.toDataURL(useJpeg ? 'image/jpeg' : 'image/png', 0.85));
    };
    img.onerror = reject;
    img.src = dataUrl;
  });
  if (!isStillCurrent()) return;
  editor.chain().focus().setImage({ src: resized }).run();
}

// For browser File objects: clipboard paste and toolbar file picker.
async function resizeAndEmbedImage(
  file: File,
  editor: Editor,
  isStillCurrent: () => boolean,
): Promise<void> {
  if (!isStillCurrent()) return;
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => resolve(e.target!.result as string);
    reader.onerror = reject;
    reader.readAsDataURL(file);
  });
  if (!isStillCurrent()) return;
  await resizeAndEmbedDataUrl(dataUrl, file.type, editor, isStillCurrent);
}

// For file paths from the Tauri drag-drop event.
// Tauri intercepts OS-level drops on all platforms and emits tauri://drag-drop
// instead of populating event.dataTransfer.files in the browser's drop event.
async function resizeAndEmbedPath(
  path: string,
  editor: Editor,
  isStillCurrent: () => boolean,
): Promise<void> {
  if (!isStillCurrent()) return;
  const ext = path.split('.').pop()?.toLowerCase() ?? '';
  const mime =
    ext === 'jpg' || ext === 'jpeg'
      ? 'image/jpeg'
      : ext === 'webp'
        ? 'image/webp'
        : ext === 'gif'
          ? 'image/gif'
          : ext === 'bmp'
            ? 'image/bmp'
            : 'image/png';
  const bytes = await readFileBytes(path);
  if (!isStillCurrent()) return;
  const uint8 = new Uint8Array(bytes);
  let binary = '';
  uint8.forEach((b) => (binary += String.fromCharCode(b)));
  await resizeAndEmbedDataUrl(`data:${mime};base64,${btoa(binary)}`, mime, editor, isStillCurrent);
}

/**
 * Blocks document-mutating transactions (including ProseMirror history undo/redo
 * shortcuts) while the editor is read-only. Programmatic `setContent` calls with
 * `emitUpdate: false` carry `preventUpdate` metadata and remain allowed.
 */
const ReadOnlyGuard = Extension.create({
  name: 'readOnlyGuard',
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey('read-only-guard'),
        filterTransaction: (tr) =>
          this.editor.isEditable || !tr.docChanged || Boolean(tr.getMeta('preventUpdate')),
      }),
    ];
  },
});

/**
 * Replaces the ProseMirror EditorState with a fresh document, selection, and
 * plugin states (clearing Undo/Redo history) without emitting an `update` event.
 */
function resetEditorDocument(editorInstance: Editor, content: string): void {
  const doc = createDocument(content, editorInstance.schema, editorInstance.options.parseOptions, {
    errorOnInvalidContent: editorInstance.options.enableContentCheck,
  });
  const nextState = EditorState.create({
    doc,
    plugins: editorInstance.state.plugins,
  });
  editorInstance.view.updateState(nextState);
  // Emit a non-document transaction so toolbar active states refresh for the new document.
  editorInstance.view.dispatch(editorInstance.state.tr.setMeta('preventUpdate', true));
}

export default function DiaryEditor(props: DiaryEditorProps) {
  const t = useI18n();
  const owner = getOwner();
  // eslint-disable-next-line no-unassigned-vars -- SolidJS assigns via ref={editorElement}; ESLint can't see the JSX assignment
  let editorElement!: HTMLDivElement;
  const [editor, setEditor] = createSignal<Editor | null>(null);
  let appliedGeneration: number | undefined;

  /**
   * Captures the active document generation, editor session, and editor instance before an
   * asynchronous image read/decode so late completions cannot mutate a different or locked entry.
   */
  const captureImageTarget = (targetEditor: Editor) => {
    const gen = untrack(() => props.documentGeneration);
    const sess = untrack(() => editorSession());
    return () =>
      !targetEditor.isDestroyed &&
      targetEditor === untrack(() => editor()) &&
      targetEditor.isEditable &&
      !untrack(() => props.locked) &&
      !untrack(() => editorDraining()) &&
      !isInputFrozen() &&
      untrack(() => props.documentGeneration) === gen &&
      untrack(() => editorSession()) === sess;
  };
  const [isDragOver, setIsDragOver] = createSignal(false);
  const [dropHint, setDropHint] = createSignal(false);
  const [linkTooltip, setLinkTooltip] = createSignal<{ href: string; x: number; y: number } | null>(
    null,
  );
  const handleAnchorActivate = (target: EventTarget | null) => {
    const anchor = (target as HTMLElement).closest('a') as HTMLAnchorElement | null;
    if (anchor) {
      const rect = anchor.getBoundingClientRect();
      setLinkTooltip({ href: anchor.getAttribute('href') ?? '', x: rect.left, y: rect.bottom });
    } else {
      setLinkTooltip(null);
    }
  };
  let dropHintTimer: ReturnType<typeof setTimeout> | undefined;

  const showDropHint = () => {
    clearTimeout(dropHintTimer);
    setDropHint(true);
    dropHintTimer = setTimeout(() => setDropHint(false), 6000);
  };

  // Collect unique font families needed: app default, entry default, and inline overrides.
  // Also subscribe to customFontsVersion so custom font changes trigger a reload.
  const fontFamiliesKey = createMemo(() => {
    void customFontsVersion(); // subscribe to custom font changes
    const families = new Set<string>();
    const appFont = preferences().editorFontFamily;
    if (appFont) families.add(appFont);
    const entryFont = props.entryMetadata?.fontFamily;
    if (entryFont) families.add(entryFont);
    extractFontFamiliesFromHtml(props.content).forEach((f) => families.add(f));
    return Array.from(families)
      .sort((a, b) => a.localeCompare(b))
      .join('|');
  });

  const allFontData = createAsyncValue(fontFamiliesKey, async (key) => {
    if (!key) return [];
    const families = key.split('|');
    const results = await Promise.all(families.map((f) => getFontData(f).catch(() => null)));
    return results.filter(Boolean);
  });

  createEffect(allFontData.value, (dataList) => {
    const existing = document.getElementById('editor-font-face');

    if (!dataList || dataList.length === 0) {
      existing?.remove();
      return;
    }

    const style = existing || document.createElement('style');
    style.id = 'editor-font-face';
    const faces: string[] = [];

    for (const data of dataList) {
      if (!data) continue;
      faces.push(
        `@font-face {`,
        `  font-family: ${cssString(data.family)};`,
        `  src: url(${data.regular});`,
        `  font-weight: 400;`,
        `  font-style: normal;`,
        `}`,
      );
      // When Bold is synthesized (Regular-only upload), omit the 700-weight face so
      // the browser can synthesize bold. Registering a fake 700-weight face pointing
      // at the Regular file would prevent browser synthesis.
      if (!data.bold_synthesized) {
        faces.push(
          `@font-face {`,
          `  font-family: ${cssString(data.family)};`,
          `  src: url(${data.bold});`,
          `  font-weight: 700;`,
          `  font-style: normal;`,
          `}`,
        );
      }
    }

    style.textContent = faces.join('\n');
    if (!existing) document.head.appendChild(style);
  });

  onCleanup(() => {
    document.getElementById('editor-font-face')?.remove();
  });

  onSettled(() => {
    if (!editorElement) return;

    // Initialize TipTap editor
    const editorInstance = new Editor({
      element: editorElement,
      extensions: [
        StarterKit.configure({
          heading: {
            levels: [1, 2, 3],
          },
          link: false,
        }),
        Placeholder.configure({
          placeholder: () => props.placeholder || 'Start writing...',
        }),
        // Underline ships with StarterKit v3 — do not register @tiptap/extension-underline
        // separately or TipTap warns about a duplicate extension name.
        Highlight.configure({ multicolor: true }),
        TextStyle,
        FontFamily,
        FontSize,
        Color,
        AlignableImage.configure({ allowBase64: true, inline: false }),
        TextAlign.configure({ types: ['heading', 'paragraph', 'image'] }),
        BidiExtension,
        ReadOnlyGuard,
        CaretGapMask,
        TimestampMark,
        LinkWithDialog,
        AttachmentRef.configure({
          missingLabel: () => t('attachments.missing'),
          titleFor: (name) => t('attachments.refTitle', { name }),
          ariaLabelFor: (name) => t('attachments.refAria', { name }),
          loadingLabel: () => t('attachments.refLoading'),
          owner: () => owner,
        }),
      ],
      content: props.content,
      // Start read-only when the entry is locked so typing is blocked before the
      // setEditable effect below runs on first paint.
      editable: !props.locked,
      editorProps: {
        attributes: {
          class: 'journal-editor-content focus:outline-none max-w-none',
          spellcheck: String(props.spellCheck ?? true),
          dir: 'auto',
        },
        handleClick(_view, _pos, event) {
          return handleEditorLinkClick(event as MouseEvent);
        },
        handleDrop(_view, event) {
          // setEditable(false) only blocks typed input; programmatic image inserts
          // below would bypass it, so refuse drops entirely on a locked entry.
          if (props.locked) return false;
          const dragEvent = event as DragEvent;
          const dt = dragEvent.dataTransfer;
          if (!dt) return false;

          const types = Array.from(dt.types ?? []);

          // URL drops: silently consume without inserting or navigating.
          // text/uri-list is present for link drags but also for browser image drags —
          // the image case is distinguished by text/html containing an <img> tag.
          // Returning true calls event.preventDefault() via ProseMirror, which is
          // defense-in-depth alongside the Rust-level on_navigation block.
          if (types.includes('text/uri-list') && !types.includes('Files')) {
            const html = dt.getData('text/html');
            if (!html || !htmlHasImages(html)) {
              dragEvent.preventDefault();
              return true;
            }
          }

          // Path A: File objects — covers virtual files exposed by some cross-app drags.
          const files = Array.from(dt.files ?? []).filter((f) => f.type.startsWith('image/'));
          if (files.length) {
            dragEvent.preventDefault();
            const isStillCurrent = captureImageTarget(editorInstance);
            files.forEach((f) =>
              resizeAndEmbedImage(f, editorInstance, isStillCurrent).catch((err) => {
                if (isStillCurrent()) console.error('[mini-diarium] image embed failed:', err);
              }),
            );
            return true;
          }

          // Path B: HTML payload — Electron/desktop apps (e.g. Typora) expose image drags
          // as text/html with data:image/... or file:// src values. Browsers (Brave, Chrome)
          // only expose HTTPS URLs which we skip — no network fetches. We still consume the
          // drop event when HTTPS images are detected to prevent TipTap from inserting
          // broken <img src="https://..."> nodes as rich text.
          const html = dt.getData('text/html');
          if (html && htmlHasImages(html)) {
            dragEvent.preventDefault();
            const { dataUrls, filePaths } = extractImageSourcesFromHtml(html);
            if (!dataUrls.length && !filePaths.length) {
              // Images are HTTP/HTTPS URLs — can't embed without network access.
              showDropHint();
              return true;
            }
            const isStillCurrent = captureImageTarget(editorInstance);
            dataUrls.forEach((url) => {
              const mime = url.split(';')[0].slice(5); // 'data:image/png;...' → 'image/png'
              resizeAndEmbedDataUrl(url, mime, editorInstance, isStillCurrent).catch((err) => {
                if (isStillCurrent()) console.error('[mini-diarium] image embed failed:', err);
              });
            });
            filePaths.forEach((path) =>
              resizeAndEmbedPath(path, editorInstance, isStillCurrent).catch((err) => {
                if (isStillCurrent()) console.error('[mini-diarium] image embed failed:', err);
              }),
            );
            return true;
          }

          return false;
        },
        handlePaste(_view, event) {
          // Same rationale as handleDrop: block programmatic image paste when locked.
          if (props.locked) return false;
          const items = Array.from(event.clipboardData?.items ?? []);
          const imageItems = items.filter((i) => i.type.startsWith('image/'));
          if (!imageItems.length) return false;
          event.preventDefault();
          const isStillCurrent = captureImageTarget(editorInstance);
          imageItems.forEach((i) => {
            const file = i.getAsFile();
            if (file)
              resizeAndEmbedImage(file, editorInstance, isStillCurrent).catch((err) => {
                if (isStillCurrent()) console.error('[mini-diarium] image embed failed:', err);
              });
          });
          return true;
        },
      },
      onUpdate: ({ transaction, appendedTransactions, editor }) => {
        // Only forward real document changes — a synthetic update (setEditable, see the
        // locked effect below) would otherwise be treated as a keystroke and overwrite the
        // entry body that a load has just committed. See isDocumentChange / TODO-0089.
        if (!isDocumentChange(transaction, appendedTransactions)) return;
        props.onUpdate?.(editor.getHTML());
      },
    });

    appliedGeneration = untrack(() => props.documentGeneration);
    setEditor(editorInstance);
    setActiveEditor(editorInstance);
    props.onSetContent?.(editorInstance.isEmpty);
    props.onEditorReady?.(editorInstance);
  });

  // Update editor content when logical document or prop changes
  createEffect(
    () => ({
      editorInstance: editor(),
      content: props.content,
      generation: props.documentGeneration,
    }),
    ({ editorInstance, content, generation }) => {
      if (!editorInstance || editorInstance.isDestroyed) return;
      if (generation !== undefined) {
        if (generation === appliedGeneration) return;
        appliedGeneration = generation;
        resetEditorDocument(editorInstance, content);
        props.onSetContent?.(editorInstance.isEmpty);
        return;
      }
      if (content !== editorInstance.getHTML()) {
        // Pass emitUpdate:false to suppress onUpdate for programmatic content loads.
        // Without this, loading an entry fires handleContentUpdate which resets the
        // debounce timer with the newly-loaded content, discarding any pending save for
        // the previous entry. It also triggers the "first keystroke creates entry" path
        // on blank days, creating a spurious entry before the user types anything.
        editorInstance.commands.setContent(content, { emitUpdate: false });
        // Notify EditorPanel of the new empty state after TipTap processes the content.
        // This replaces the editorIsEmpty update that onUpdate previously provided:
        // EditorPanel uses this signal to re-evaluate addDisabled correctly.
        props.onSetContent?.(editorInstance.isEmpty);
      }
    },
  );

  // Update spellcheck attribute when prop changes
  createEffect(
    () => ({ editorInstance: editor(), spellCheck: props.spellCheck ?? true }),
    ({ editorInstance, spellCheck }) => {
      if (editorInstance) {
        const editorElement = editorInstance.view.dom;
        editorElement.setAttribute('spellcheck', String(spellCheck));
      }
    },
  );

  // Toggle read-only state when the entry's lock changes (TODO-0071).
  createEffect(
    () => ({ editorInstance: editor(), locked: props.locked ?? false }),
    ({ editorInstance, locked }) => {
      if (editorInstance && !editorInstance.isDestroyed) {
        // emitUpdate=false: setEditable() otherwise emits a synthetic `update` carrying the
        // current document even though nothing changed. This effect re-runs whenever
        // dayEntries/currentIndex change (props.locked reads both), i.e. on every entry
        // load and save — so the default would fire a stream of fake "edits". See TODO-0089
        // and the onUpdate guard above.
        editorInstance.setEditable(!locked, false);
      }
    },
  );

  // Dispatch a transaction whenever the placeholder prop changes so ProseMirror re-runs its
  // decoration pass and picks up the new value from the placeholder callback above.
  createEffect(
    () => ({ newPlaceholder: props.placeholder, editorInstance: editor() }),
    ({ newPlaceholder, editorInstance }) => {
      if (!editorInstance || editorInstance.isDestroyed) return;
      void newPlaceholder;
      editorInstance.view.dispatch(editorInstance.state.tr);
    },
  );

  onCleanup(() => {
    const current = editor();
    if (current) {
      clearActiveEditor(current);
      current.destroy();
    }
    clearTimeout(dropHintTimer);
  });

  return (
    <div
      class={`writing-surface transition-colors duration-150 bg-primary ${isDragOver() ? 'editor-drag-over' : ''}`}
      style={{
        '--editor-font-size': `${props.entryMetadata?.fontSize ?? preferences().editorFontSize}px`,
        '--editor-font-family':
          props.entryMetadata?.fontFamily ?? preferences().editorFontFamily ?? 'inherit',
      }}
      onDragOver={(e) => {
        const types = Array.from(e.dataTransfer?.types ?? []);
        if (types.includes('Files')) {
          // File drag from OS — we know we can handle it, show the ring.
          setIsDragOver(true);
          e.preventDefault();
        } else if (types.includes('text/html')) {
          // HTML payload drag — we can't read the data yet to know if it contains
          // embeddable images (getData is unavailable in dragover for security reasons),
          // so allow the drop without showing the ring to avoid a false promise.
          e.preventDefault();
        }
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node)) {
          setIsDragOver(false);
        }
      }}
      onDrop={() => setIsDragOver(false)}
    >
      <EditorToolbar
        editor={editor()}
        locked={props.locked}
        onInsertImage={(file) => {
          const e = editor();
          if (e) {
            const isStillCurrent = captureImageTarget(e);
            resizeAndEmbedImage(file, e, isStillCurrent).catch((err) => {
              if (isStillCurrent()) console.error('[mini-diarium] image embed failed:', err);
            });
          }
        }}
        onInsertExistingImage={() => setIsImagePickerOpen(true)}
        onImportMarkdown={props.onImportMarkdown}
        entryMetadata={props.entryMetadata}
        onEntryMetadataChange={props.onEntryMetadataChange}
      />
      <Show when={isImagePickerOpen()}>
        <ImagePickerOverlay
          onInsert={(dataUrl) => {
            // Locked entries reject programmatic inserts (mirrors handleDrop/handlePaste).
            if (props.locked) return;
            // Insert verbatim — no canvas re-encode — so save preserves the original fingerprint.
            editor()?.chain().focus().setImage({ src: dataUrl }).run();
          }}
          onClose={() => setIsImagePickerOpen(false)}
        />
      </Show>
      <div
        class="writing-body py-4"
        onMouseOver={(e) => handleAnchorActivate(e.target)}
        onFocus={(e) => handleAnchorActivate(e.target)}
        onMouseLeave={() => setLinkTooltip(null)}
        onBlur={() => setLinkTooltip(null)}
      >
        <div ref={editorElement} />
      </div>
      <Show when={linkTooltip()}>
        {(tooltip) => (
          <FloatingTooltip x={tooltip().x} y={tooltip().y}>
            <div class="max-w-xs break-all font-mono text-primary">{tooltip().href}</div>
            <div class="text-tertiary">
              {t('link.tooltipOpen', { shortcut: getLinkOpenShortcutLabel() })}
            </div>
          </FloatingTooltip>
        )}
      </Show>
      <Show when={dropHint()}>
        <div class="mx-4 mb-3 flex items-start justify-between gap-2 border rounded-md p-2.5 bg-secondary border-primary">
          <p class="text-xs text-secondary">{t('editor.dropRejectedWebImage')}</p>
          <button
            onClick={() => setDropHint(false)}
            class="flex-shrink-0 text-xs leading-none text-tertiary hover:text-primary"
            aria-label="Dismiss"
          >
            ×
          </button>
        </div>
      </Show>
    </div>
  );
}
