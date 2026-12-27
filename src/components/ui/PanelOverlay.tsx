import type { JSX } from '@solidjs/web';
import { X } from '@lucide/solid';
import { Dialog } from './Dialog';
import { useI18n } from '../../i18n';

interface PanelOverlayProps {
  isOpen: boolean;
  onClose: () => void;
  title: string;
  testId: string;
  children: JSX.Element;
}

/** A dialog around one Preferences panel, for the unlock screen, which has no Preferences. */
export default function PanelOverlay(props: PanelOverlayProps) {
  const t = useI18n();

  return (
    <Dialog
      open={props.isOpen}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid={props.testId}
            class="relative w-full max-w-2xl rounded-lg bg-primary p-8 data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={(e: KeyboardEvent) => {
              if (e.key === 'Escape') props.onClose();
            }}
          >
            <Dialog.Title class="text-lg font-semibold text-primary mb-4">
              {props.title}
            </Dialog.Title>

            <div class="-mx-8 px-8 overflow-y-auto max-h-[65vh]">{props.children}</div>

            <Dialog.CloseButton class="absolute top-5 right-5 rounded-md p-1 text-tertiary hover:bg-hover hover:text-secondary focus:outline-none focus:ring-2 focus:ring-inset focus:ring-blue-500 transition-colors">
              <span class="sr-only">{t('common.close')}</span>
              <X size={20} />
            </Dialog.CloseButton>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
