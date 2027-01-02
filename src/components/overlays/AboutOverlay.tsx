import { createSignal, createEffect, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import { getVersion } from '@tauri-apps/api/app';
import { openUrlSuppressingFocusLoss } from '../../lib/dialog';
import { useI18n } from '../../i18n';
import { X, GitFork, BookOpen, Compass, Heart } from '@lucide/solid';
import { replayOnboarding } from '../../state/onboarding';
import { setIsProjectSupportOpen, setProjectSupportEntry } from '../../state/ui';
import Wordmark from '../brand/Wordmark';

interface AboutOverlayProps {
  isOpen: boolean;
  onClose: () => void;
}

export default function AboutOverlay(props: AboutOverlayProps) {
  const t = useI18n();
  const [version, setVersion] = createSignal('');

  createEffect(
    () => props.isOpen,
    (isOpen) => {
      if (isOpen) {
        getVersion()
          .then(setVersion)
          .catch(() => setVersion(''));
      }
    },
  );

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
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-w-sm w-full rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
          >
            {/* Title row */}
            <div class="mb-6 flex items-center justify-between">
              <Dialog.Title class="text-lg font-semibold text-primary">
                {t('about.title')}
              </Dialog.Title>
              <Dialog.CloseButton
                class="rounded-md p-1 transition-colors hover:bg-hover"
                aria-label={t('about.closeAria')}
              >
                <X size={20} class="text-tertiary" />
              </Dialog.CloseButton>
            </div>

            {/* Logo + name + version */}
            <div class="mb-6 flex flex-col items-center gap-3">
              <img src="/logo-transparent.svg" alt="" class="h-16 w-16 rounded-xl" />
              <div class="text-center">
                <p class="mb-1 flex justify-center text-primary">
                  <Wordmark class="h-5" label={t('about.appName')} />
                </p>
                <p class="text-xs text-tertiary">{t('about.formerlyName')}</p>
                <Show when={version()}>
                  <p class="text-sm text-secondary">{t('about.version', { version: version() })}</p>
                </Show>
              </div>
            </div>

            {/* Description */}
            <p class="mb-6 text-center text-sm text-secondary">{t('about.description')}</p>

            {/* Meta */}
            <div class="mb-4 border-t pt-4 text-sm text-secondary border-primary space-y-1">
              <p>{t('about.license')}</p>
              <p>{t('about.copyright')}</p>
            </div>

            {/* GitHub + Documentation links */}
            <div class="mb-6 flex flex-col items-center gap-2">
              <div class="flex justify-center gap-3">
                <button
                  onClick={() =>
                    openUrlSuppressingFocusLoss('https://github.com/fjrevoredo/mini-diarium')
                  }
                  class="flex items-center gap-2 border rounded-full px-4 py-2 text-sm transition-colors text-secondary border-primary hover:bg-hover hover:text-primary"
                >
                  <GitFork size={15} />
                  {t('about.githubLink')}
                </button>
                <button
                  onClick={() => openUrlSuppressingFocusLoss('https://fenmark.app/docs/')}
                  class="flex items-center gap-2 border rounded-full px-4 py-2 text-sm transition-colors text-secondary border-primary hover:bg-hover hover:text-primary"
                >
                  <BookOpen size={15} />
                  {t('about.docsLink')}
                </button>
              </div>
              <p class="text-xs text-tertiary">{t('about.opensInBrowser')}</p>
            </div>

            {/* Support Fenmark */}
            <div class="mb-6 flex justify-center">
              <button
                onClick={() => {
                  setProjectSupportEntry('about');
                  setIsProjectSupportOpen(true);
                  props.onClose();
                }}
                class="flex items-center gap-2 border rounded-full px-4 py-2 text-sm transition-colors text-secondary border-primary hover:bg-hover hover:text-primary"
              >
                <Heart size={15} class="text-pink-500" />
                {t('about.supportLink')}
              </button>
            </div>

            {/* Footer: tour shortcut + close */}
            <div class="flex items-center justify-between">
              <button
                onClick={() => {
                  props.onClose();
                  replayOnboarding();
                }}
                class="flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm transition-colors text-secondary hover:bg-hover hover:text-primary"
              >
                <Compass size={15} />
                {t('about.showTour')}
              </button>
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
