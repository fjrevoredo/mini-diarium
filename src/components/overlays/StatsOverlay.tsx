import { createSignal, createEffect, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import { getStatistics, type Statistics } from '../../lib/tauri';
import { useI18n } from '../../i18n';
import { preferences } from '../../state/preferences';
import { mapTauriError } from '../../lib/errors';
import { X } from '@lucide/solid';

interface StatsOverlayProps {
  isOpen: boolean;
  onClose: () => void;
}

export default function StatsOverlay(props: StatsOverlayProps) {
  const t = useI18n();

  const [stats, setStats] = createSignal<Statistics | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  // Fetch statistics when dialog opens
  createEffect(
    () => props.isOpen,
    (isOpen) => {
      if (isOpen) {
        void loadStatistics();
      }
    },
  );

  const loadStatistics = async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await getStatistics();
      setStats(result);
    } catch (err) {
      setError(mapTauriError(err, t));
    } finally {
      setLoading(false);
    }
  };

  const handleOpenChange = (open: boolean) => {
    if (!open) {
      props.onClose();
    }
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      props.onClose();
    }
  };

  // Format numbers with locale separators
  const formatNumber = (num: number, decimals: number = 0): string => {
    return num.toLocaleString(preferences().language, {
      minimumFractionDigits: decimals,
      maximumFractionDigits: decimals,
    });
  };

  // Format decimal with max 1 decimal place
  const formatDecimal = (num: number): string => {
    if (num === Math.floor(num)) {
      return formatNumber(num, 0);
    }
    return formatNumber(num, 1);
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
            data-testid="stats-overlay"
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-w-md w-full rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={handleKeyDown}
          >
            <div class="mb-4 flex items-center justify-between">
              <Dialog.Title class="text-lg font-semibold text-primary">
                {t('stats.title')}
              </Dialog.Title>
              <Dialog.CloseButton
                class="rounded-md p-1 transition-colors hover:bg-hover"
                aria-label={t('stats.closeAria')}
              >
                <X size={20} class="text-tertiary" />
              </Dialog.CloseButton>
            </div>

            <Dialog.Description class="mb-6 text-sm text-secondary">
              {t('stats.description')}
            </Dialog.Description>

            <Show when={loading()}>
              <div class="flex items-center justify-center py-12" aria-busy="true">
                <div
                  class="spinner-border h-8 w-8 animate-spin border-b-2 rounded-full"
                  aria-label={t('stats.loadingAria')}
                />
              </div>
            </Show>

            <Show when={error()}>
              <div role="alert" class="mb-4 border rounded-md p-4 bg-error border-error">
                <p class="text-sm text-error">{error()}</p>
              </div>
            </Show>

            <Show when={!loading() && !error() && stats()}>
              {/* Current Streak hero card — the streak is the stat most worth glancing at */}
              <div class="mb-4 rounded-md p-4 text-center bg-tertiary">
                <div class="text-interactive text-3xl font-bold">
                  {t(stats()!.current_streak === 1 ? 'stats.day_one' : 'stats.day_other', {
                    count: stats()!.current_streak,
                  })}
                </div>
                <div class="mt-1 text-sm font-medium text-secondary">
                  {t('stats.currentStreak')}
                </div>
                <div class="mt-3 flex items-center justify-center gap-1 text-sm text-tertiary">
                  <span>{t('stats.bestStreak')}</span>
                  <span class="font-medium text-secondary">
                    {t(stats()!.best_streak === 1 ? 'stats.day_one' : 'stats.day_other', {
                      count: stats()!.best_streak,
                    })}
                  </span>
                </div>
              </div>

              <div class="space-y-4">
                {/* Total Entries */}
                <div class="flex items-center justify-between border-b pb-3 border-primary">
                  <span class="text-sm font-medium text-secondary">{t('stats.totalEntries')}</span>
                  <span class="text-lg font-semibold text-primary">
                    {formatNumber(stats()!.total_entries)}
                  </span>
                </div>

                {/* Entries per Week */}
                <div class="flex items-center justify-between border-b pb-3 border-primary">
                  <span class="text-sm font-medium text-secondary">
                    {t('stats.entriesPerWeek')}
                  </span>
                  <span class="text-lg font-semibold text-primary">
                    {formatDecimal(stats()!.entries_per_week)}
                  </span>
                </div>

                {/* Total Words */}
                <div class="flex items-center justify-between border-b pb-3 border-primary">
                  <span class="text-sm font-medium text-secondary">{t('stats.totalWords')}</span>
                  <span class="text-lg font-semibold text-primary">
                    {formatNumber(stats()!.total_words)}
                  </span>
                </div>

                {/* Average Words per Entry */}
                <div class="flex items-center justify-between">
                  <span class="text-sm font-medium text-secondary">
                    {t('stats.avgWordsPerEntry')}
                  </span>
                  <span class="text-lg font-semibold text-primary">
                    {formatDecimal(stats()!.avg_words_per_entry)}
                  </span>
                </div>
              </div>
            </Show>

            <div class="mt-6 flex justify-end">
              <button
                onClick={() => props.onClose()}
                class="rounded-md px-4 py-2 text-sm font-medium transition-colors bg-tertiary text-secondary hover:bg-hover"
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
