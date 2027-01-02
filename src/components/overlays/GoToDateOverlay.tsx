import { createSignal } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import { isGoToDateOpen, setIsGoToDateOpen, selectedDate, requestDateChange } from '../../state/ui';
import { getTodayString, isValidDate } from '../../lib/dates';
import { preferences } from '../../state/preferences';
import { useI18n } from '../../i18n';

export default function GoToDateOverlay() {
  const t = useI18n();
  const [dateInput, setDateInput] = createSignal(selectedDate());

  // Reset input when dialog opens
  const handleOpenChange = (open: boolean) => {
    if (open) {
      setDateInput(selectedDate());
    }
    setIsGoToDateOpen(open);
  };

  // Check if submit should be disabled
  const isSubmitDisabled = () => {
    const input = dateInput();

    // Invalid date format
    if (!isValidDate(input)) {
      return true;
    }

    // Unchanged from current selection
    if (input === selectedDate()) {
      return true;
    }

    // Future date check (controlled by preference)
    if (!preferences().allowFutureEntries) {
      const today = getTodayString();
      if (input > today) {
        return true;
      }
    }

    return false;
  };

  // Handle form submission
  const handleSubmit = async (e: Event) => {
    e.preventDefault();

    if (!isSubmitDisabled()) {
      if (!(await requestDateChange(dateInput()))) return;
      setIsGoToDateOpen(false);
    }
  };

  // Handle Escape key
  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      setIsGoToDateOpen(false);
    }
  };

  return (
    <Dialog open={isGoToDateOpen()} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center">
          <Dialog.Content
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-w-md w-full rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={handleKeyDown}
          >
            <Dialog.Title class="mb-4 text-lg font-semibold text-primary">
              {t('goToDate.title')}
            </Dialog.Title>

            <Dialog.Description class="mb-4 text-sm text-secondary">
              {t('goToDate.description')}
            </Dialog.Description>

            <form onSubmit={handleSubmit} class="space-y-4">
              <div>
                <label for="date-input" class="mb-2 block text-sm font-medium text-secondary">
                  {t('goToDate.selectDateLabel')}
                </label>
                <input
                  id="date-input"
                  type="date"
                  value={dateInput()}
                  onInput={(e) => setDateInput(e.currentTarget.value)}
                  class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
                  autofocus
                />
              </div>

              <div class="flex justify-end gap-3">
                <button
                  type="button"
                  onClick={() => setIsGoToDateOpen(false)}
                  class="border rounded-md px-4 py-2 text-sm font-medium bg-primary text-secondary border-primary focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 hover:bg-hover"
                >
                  {t('common.cancel')}
                </button>
                <button
                  type="submit"
                  disabled={isSubmitDisabled()}
                  class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
                >
                  {t('goToDate.goToDate')}
                </button>
              </div>
            </form>

            <Dialog.CloseButton class="absolute right-4 top-4 inline-flex items-center justify-center rounded-md p-1 text-tertiary focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-inset hover:bg-hover hover:text-secondary">
              <span class="sr-only">{t('goToDate.closeAria')}</span>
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
