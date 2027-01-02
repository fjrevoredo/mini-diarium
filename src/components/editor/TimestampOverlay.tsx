import { createSignal } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import type { Editor } from '@tiptap/core';
import { useI18n } from '../../i18n';
import { preferences, setPreferences } from '../../state/preferences';

interface TimestampOverlayProps {
  editor: Editor | null;
  isOpen: boolean;
  onClose: () => void;
}

const formatTimestamp = (format: '12h' | '24h', precision: 'hm' | 'hms'): string => {
  const now = new Date();
  const options: Intl.DateTimeFormatOptions = {
    hour: '2-digit',
    minute: '2-digit',
    second: precision === 'hms' ? '2-digit' : undefined,
    hour12: format === '12h',
  };
  return now.toLocaleTimeString('en-US', options);
};

export default function TimestampOverlay(props: TimestampOverlayProps) {
  const t = useI18n();
  const [format, setFormat] = createSignal<'12h' | '24h'>(preferences().timestampFormat);
  const [precision, setPrecision] = createSignal<'hm' | 'hms'>(preferences().timestampPrecision);

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') props.onClose();
  };

  const handleConfirm = () => {
    if (!props.editor) return;
    const formatted = formatTimestamp(format(), precision());
    props.editor.chain().focus().insertContent(`<span class="timestamp">${formatted}</span>`).run();
    props.onClose();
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
              {t('timestamp.popupTitle')}
            </Dialog.Title>

            <div class="space-y-4">
              <div>
                <label
                  for="timestamp-format-select"
                  class="mb-2 block text-sm font-medium text-secondary"
                >
                  {t('timestamp.formatLabel')}
                </label>
                <select
                  id="timestamp-format-select"
                  value={format()}
                  onChange={(e) => {
                    const val = e.currentTarget.value as '12h' | '24h';
                    setFormat(val);
                    setPreferences({ timestampFormat: val });
                  }}
                  class="h-8 w-full border rounded px-2 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-[var(--border-focus)]"
                  data-testid="timestamp-format-select"
                >
                  <option value="12h">{t('timestamp.format12h')}</option>
                  <option value="24h">{t('timestamp.format24h')}</option>
                </select>
              </div>

              <div>
                <label
                  for="timestamp-precision-select"
                  class="mb-2 block text-sm font-medium text-secondary"
                >
                  {t('timestamp.precisionLabel')}
                </label>
                <select
                  id="timestamp-precision-select"
                  value={precision()}
                  onChange={(e) => {
                    const val = e.currentTarget.value as 'hm' | 'hms';
                    setPrecision(val);
                    setPreferences({ timestampPrecision: val });
                  }}
                  class="h-8 w-full border rounded px-2 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-[var(--border-focus)]"
                  data-testid="timestamp-precision-select"
                >
                  <option value="hm">{t('timestamp.precisionHm')}</option>
                  <option value="hms">{t('timestamp.precisionHms')}</option>
                </select>
              </div>

              <div class="flex justify-end gap-3">
                <button
                  type="button"
                  onClick={() => props.onClose()}
                  class="border rounded-md px-4 py-2 text-sm font-medium bg-primary text-secondary border-primary focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 hover:bg-hover"
                >
                  {t('common.cancel')}
                </button>
                <button
                  type="button"
                  onClick={handleConfirm}
                  disabled={!props.editor}
                  class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
                  data-testid="timestamp-insert-button"
                >
                  {t('timestamp.insert')}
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
