import { Dialog } from '../ui/Dialog';
import {
  isConfirmDialogOpen,
  confirmDialogMessage,
  confirmDialogTitle,
  confirmDialogConfirmLabel,
  respondToConfirm,
} from '../../state/confirm-dialog';
import { useI18n } from '../../i18n';

/**
 * In-app confirm dialog (TODO-0104). Dismissable **only** via the Cancel/Confirm
 * buttons — Escape, backdrop click, and a close icon are all deliberately inert. See the
 * entry-persistence-consent-gate-plan.md Task 2.2 for the verified Kobalte source behavior
 * this depends on: `modal` defaults to `true` (blocks focus-outside dismissal already),
 * and `onEscapeKeyDown`/`onPointerDownOutside` must each call `preventDefault()` with no
 * further action to suppress the two dismiss paths modal alone does not block.
 */
export default function ConfirmDialog() {
  const t = useI18n();
  return (
    <Dialog open={isConfirmDialogOpen()} onOpenChange={() => {}}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center">
          <Dialog.Content
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-w-md w-full rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            data-testid="confirm-dialog"
            onEscapeKeyDown={(e) => e.preventDefault()}
            onPointerDownOutside={(e) => e.preventDefault()}
          >
            <Dialog.Title class="mb-4 text-lg font-semibold text-primary">
              {confirmDialogTitle()}
            </Dialog.Title>

            <Dialog.Description class="mb-6 text-sm text-secondary">
              {confirmDialogMessage()}
            </Dialog.Description>

            <div class="flex justify-end gap-3">
              <button
                type="button"
                data-testid="confirm-dialog-cancel-button"
                onClick={() => respondToConfirm(false)}
                class="border rounded-md px-4 py-2 text-sm font-medium bg-primary text-secondary border-primary focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 hover:bg-hover"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                data-testid="confirm-dialog-confirm-button"
                onClick={() => respondToConfirm(true)}
                class="interactive-destructive rounded-md px-4 py-2 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-red-500"
              >
                {confirmDialogConfirmLabel() || t('editor.deleteEntry')}
              </button>
            </div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
