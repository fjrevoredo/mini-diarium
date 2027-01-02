import { createEffect, createSignal, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import type { Editor } from '@tiptap/core';
import { useI18n } from '../../i18n';
import { normalizeSafeLink } from '../../lib/safe-links';

interface LinkOverlayProps {
  editor: Editor | null;
  isOpen: boolean;
  onClose: () => void;
}

type LinkMode = 'edit' | 'wrap-selection' | 'insert';

// Capture the link-relevant editor state at the moment the dialog opens.
// Done as a plain (snapshot) function so the mode, URL, and label do not
// drift while the user is typing in the dialog — the editor's selection
// is unreliable after the input takes focus.
function snapshotEditor(editor: Editor | null): {
  mode: LinkMode;
  initialHref: string;
  initialLabel: string;
} {
  if (!editor) {
    return { mode: 'insert', initialHref: '', initialLabel: '' };
  }
  if (editor.isActive('link')) {
    const href = (editor.getAttributes('link').href as string | undefined) ?? '';
    const { from, to } = editor.state.selection;
    const initialLabel = editor.state.doc.textBetween(from, to, '\n', '\n');
    return { mode: 'edit', initialHref: href, initialLabel };
  }
  const selection = editor.state?.selection;
  if (selection && selection.from !== selection.to) {
    const initialLabel = editor.state.doc.textBetween(selection.from, selection.to, '\n', '\n');
    return { mode: 'wrap-selection', initialHref: '', initialLabel };
  }
  return { mode: 'insert', initialHref: '', initialLabel: '' };
}

export default function LinkOverlay(props: LinkOverlayProps) {
  const t = useI18n();
  const [urlInput, setUrlInput] = createSignal('');
  const [labelInput, setLabelInput] = createSignal('');
  const [touched, setTouched] = createSignal(false);
  const [mode, setMode] = createSignal<LinkMode>('insert');
  const [initialLabel, setInitialLabel] = createSignal('');

  // Snapshot mode + initial URL/label ONCE when the dialog opens. We do
  // NOT use a memo that re-reads editor.state on every render, because
  // the editor's selection can change as the user types in the dialog
  // (autofocus steals focus, which TipTap may treat as a selection
  // collapse). The mode, label, and edit-mode URL must stay stable for
  // the lifetime of the dialog.
  createEffect(
    () => props.isOpen,
    (isOpen) => {
      if (!isOpen) return;
      const snap = snapshotEditor(props.editor);
      setMode(snap.mode);
      setUrlInput(snap.initialHref);
      setLabelInput(snap.initialLabel);
      setInitialLabel(snap.initialLabel);
      setTouched(false);
    },
  );

  const titleText = () => {
    switch (mode()) {
      case 'edit':
        return t('link.editTitle');
      case 'wrap-selection':
        return t('link.wrapSelectionTitle');
      case 'insert':
      default:
        return t('link.insertTitle');
    }
  };

  const confirmLabel = () => {
    switch (mode()) {
      case 'edit':
        return t('link.update');
      case 'wrap-selection':
        return t('link.apply');
      case 'insert':
      default:
        return t('link.insert');
    }
  };

  const trimmedUrl = () => urlInput().trim();
  const normalizedUrl = () => normalizeSafeLink(urlInput());
  const trimmedLabel = () => labelInput().trim();

  // URL is valid if the normalized form is non-empty. The normalized form
  // is "" for empty input or for unsafe protocols (javascript:, data:,
  // vbscript:, file:). For bare domains like "example.com", the normalized
  // form is "https://example.com" — valid.
  const urlIsValid = () => normalizedUrl() !== null;

  const applyLink = () => {
    const editor = props.editor;
    if (!editor) return;
    setTouched(true);
    if (!urlIsValid()) return;

    const href = normalizedUrl();
    if (!href) return;
    // If the label is empty, fall back to what the user typed as the URL
    // (not the auto-prefixed normalized form). This way a bare domain
    // like "example.com" reads as "example.com" in the body, not the
    // auto-prepended "https://example.com" that the user did not type.
    const label = trimmedLabel() || trimmedUrl();
    const currentMode = mode();

    if (currentMode === 'edit') {
      if (trimmedLabel() === initialLabel()) {
        // URL only changed: setLink preserves existing formatting inside the link text
        editor.chain().focus().extendMarkRange('link').setLink({ href }).run();
      } else {
        editor
          .chain()
          .focus()
          .extendMarkRange('link')
          .deleteSelection()
          .insertContent({ type: 'text', text: label, marks: [{ type: 'link', attrs: { href } }] })
          .run();
      }
    } else if (currentMode === 'wrap-selection') {
      if (trimmedLabel() === initialLabel()) {
        // Text unchanged: apply the mark to the existing selection (preserves bold, etc.)
        editor.chain().focus().extendMarkRange('link').setLink({ href }).run();
      } else {
        editor
          .chain()
          .focus()
          .deleteSelection()
          .insertContent({ type: 'text', text: label, marks: [{ type: 'link', attrs: { href } }] })
          .run();
      }
    } else {
      // Insert mode — no selection to replace.
      editor
        .chain()
        .focus()
        .insertContent({
          type: 'text',
          text: label,
          marks: [{ type: 'link', attrs: { href } }],
        })
        .run();
    }
    props.onClose();
  };

  const handleRemove = () => {
    const editor = props.editor;
    if (!editor) return;
    editor.chain().focus().extendMarkRange('link').unsetLink().run();
    props.onClose();
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      props.onClose();
    } else if (e.key === 'Enter' && !e.shiftKey && e.target instanceof HTMLInputElement) {
      e.preventDefault();
      applyLink();
    }
  };

  return (
    <Dialog open={props.isOpen} onOpenChange={(open) => !open && props.onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center">
          <Dialog.Content
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-w-sm w-full rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={handleKeyDown}
          >
            <Dialog.Title class="mb-4 text-lg font-semibold text-primary">
              {titleText()}
            </Dialog.Title>

            <div class="space-y-4">
              <div>
                <label for="link-url-input" class="mb-2 block text-sm font-medium text-secondary">
                  {t('link.urlLabel')}
                </label>
                <input
                  id="link-url-input"
                  type="text"
                  inputmode="url"
                  value={urlInput()}
                  onInput={(e) => setUrlInput(e.currentTarget.value)}
                  placeholder={t('link.urlPlaceholder')}
                  class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
                  autofocus
                  data-testid="link-url-input"
                  aria-invalid={touched() && !urlIsValid() ? 'true' : 'false'}
                />
                <Show when={touched() && !urlIsValid()}>
                  <p class="mt-2 text-xs text-error" role="alert">
                    {t('link.urlRequiredError')}
                  </p>
                </Show>
              </div>

              <div>
                <label for="link-label-input" class="mb-2 block text-sm font-medium text-secondary">
                  {t('link.labelLabel')}
                </label>
                <input
                  id="link-label-input"
                  type="text"
                  value={labelInput()}
                  onInput={(e) => setLabelInput(e.currentTarget.value)}
                  placeholder={t('link.labelPlaceholder')}
                  class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
                  data-testid="link-label-input"
                />
                <p class="mt-1 text-xs text-tertiary">{t('link.labelHint')}</p>
              </div>

              <p class="text-xs text-tertiary">{t('link.openInBrowserHint')}</p>

              <div class="flex flex-wrap items-center justify-end gap-2">
                <Show when={mode() === 'edit'}>
                  <button
                    type="button"
                    onClick={handleRemove}
                    class="text-destructive mr-auto border rounded-md px-4 py-2 text-sm font-medium bg-primary border-primary focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 hover:bg-hover"
                    data-testid="link-remove-button"
                  >
                    {t('link.remove')}
                  </button>
                </Show>
                <button
                  type="button"
                  onClick={() => props.onClose()}
                  class="border rounded-md px-4 py-2 text-sm font-medium bg-primary text-secondary border-primary focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 hover:bg-hover"
                >
                  {t('common.cancel')}
                </button>
                <button
                  type="button"
                  onClick={applyLink}
                  disabled={!props.editor || !urlIsValid()}
                  class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
                  data-testid="link-confirm-button"
                >
                  {confirmLabel()}
                </button>
              </div>
            </div>

            <Dialog.CloseButton class="absolute right-4 top-4 inline-flex items-center justify-center rounded-md p-1 text-tertiary focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-inset hover:bg-hover hover:text-secondary">
              <span class="sr-only">{t('common.close')}</span>
              <svg
                class="h-5 w-5"
                xmlns="http://www.w3.org/2000/svg"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                aria-hidden="true"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  stroke-width="2"
                  d="M6 18L18 6M6 6l12 12"
                />
              </svg>
            </Dialog.CloseButton>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
