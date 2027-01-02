import { Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import { openUrlSuppressingFocusLoss } from '../../lib/dialog';
import { ExternalLink, X } from '@lucide/solid';
import { useI18n } from '../../i18n';
import type { NotificationEntry } from '../../state/notifications';
import { parseMarkdownToHtml } from '../../lib/markdown';
import { typeBadgeLabel } from './NotificationsOverlay';

interface NotificationDetailDialogProps {
  isOpen: boolean;
  entry: NotificationEntry;
  onClose: () => void;
}

export default function NotificationDetailDialog(props: NotificationDetailDialogProps) {
  const t = useI18n();

  const handleOpenChange = (open: boolean) => {
    if (!open) props.onClose();
  };

  return (
    <Dialog open={props.isOpen} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid="notification-detail-dialog"
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 relative max-w-xl w-full rounded-lg p-8 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
          >
            {/* Header */}
            <div class="mb-4 flex items-center justify-between">
              <div class="min-w-0 flex items-center gap-2">
                <span class="shrink-0 rounded-full px-2 py-0.5 text-xs font-medium bg-tertiary text-secondary">
                  {typeBadgeLabel(t, props.entry.type)}
                </span>
                <Dialog.Title class="truncate text-lg font-semibold text-primary">
                  {props.entry.title}
                </Dialog.Title>
              </div>
              <button
                onClick={() => props.onClose()}
                class="shrink-0 rounded-md p-1 transition-colors hover:bg-hover"
                aria-label={t('notifications.detailCloseAria')}
              >
                <X size={20} class="text-tertiary" />
              </button>
            </div>

            {/* Body */}
            <div class="max-h-[65vh] overflow-y-auto px-8 py-1 -mx-8 -my-1 space-y-4">
              <div
                class="[&_a]:text-interactive text-sm text-secondary [&_h1]:mb-1 [&_h2]:mb-1 [&_h3]:mb-1 [&_li]:mb-0.5 [&_p:last-child]:mb-0 [&_p]:mb-1 [&_ul]:list-disc [&_ul]:pl-4 [&_h1]:text-base [&_h2]:text-base [&_h3]:text-sm [&_h1]:font-semibold [&_h2]:font-semibold [&_h3]:font-semibold [&_strong]:font-semibold [&_h1]:text-primary [&_h2]:text-primary [&_h3]:text-primary"
                // eslint-disable-next-line solid/no-innerhtml
                innerHTML={parseMarkdownToHtml(props.entry.body!)}
              />
            </div>

            {/* Footer */}
            <div class="mt-4 flex items-center justify-between border-t pt-4 border-primary">
              <Show when={props.entry.linkUrl && props.entry.linkLabel} fallback={<span />}>
                <button
                  onClick={() => openUrlSuppressingFocusLoss(props.entry.linkUrl!)}
                  class="text-interactive flex items-center gap-1 text-xs hover:underline"
                  data-testid="notification-detail-link"
                >
                  {props.entry.linkLabel}
                  <ExternalLink size={12} />
                </button>
              </Show>
              <button
                onClick={() => props.onClose()}
                class="rounded-md px-4 py-2 text-sm font-medium transition-colors bg-tertiary text-secondary hover:bg-hover"
                data-testid="notification-detail-close-button"
              >
                {t('common.close')}
              </button>
            </div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
