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
            class="w-full max-w-sm rounded-lg bg-primary p-6 data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
          >
            {/* Title row */}
            <div class="flex items-center justify-between mb-6">
              <Dialog.Title class="text-lg font-semibold text-primary">
                {t('about.title')}
              </Dialog.Title>
              <Dialog.CloseButton
                class="rounded-md p-1 hover:bg-hover transition-colors"
                aria-label={t('about.closeAria')}
              >
                <X size={20} class="text-tertiary" />
              </Dialog.CloseButton>
            </div>

            {/* Logo + name + version */}
            <div class="flex flex-col items-center gap-3 mb-6">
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
            <p class="text-sm text-secondary text-center mb-6">{t('about.description')}</p>

            {/* Meta */}
            <div class="space-y-1 text-sm text-secondary border-t border-primary pt-4 mb-4">
              <p>{t('about.license')}</p>
              <p>{t('about.copyright')}</p>
            </div>

            {/* GitHub + Documentation links */}
            <div class="flex flex-col items-center gap-2 mb-6">
              <div class="flex justify-center gap-3">
                <button
                  onClick={() =>
                    openUrlSuppressingFocusLoss('https://github.com/fjrevoredo/mini-diarium')
                  }
                  class="flex items-center gap-2 rounded-full border border-primary px-4 py-2 text-sm text-secondary hover:bg-hover hover:text-primary transition-colors"
                >
                  <GitFork size={15} />
                  {t('about.githubLink')}
                </button>
                <button
                  onClick={() => openUrlSuppressingFocusLoss('https://fenmark.app/docs/')}
                  class="flex items-center gap-2 rounded-full border border-primary px-4 py-2 text-sm text-secondary hover:bg-hover hover:text-primary transition-colors"
                >
                  <BookOpen size={15} />
                  {t('about.docsLink')}
                </button>
              </div>
              <p class="text-xs text-tertiary">{t('about.opensInBrowser')}</p>
            </div>

            {/* Support Fenmark */}
            <div class="flex justify-center mb-6">
              <button
                onClick={() => {
                  setProjectSupportEntry('about');
                  setIsProjectSupportOpen(true);
                  props.onClose();
                }}
                class="flex items-center gap-2 rounded-full border border-primary px-4 py-2 text-sm text-secondary hover:bg-hover hover:text-primary transition-colors"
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
                class="flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm text-secondary hover:bg-hover hover:text-primary transition-colors"
              >
                <Compass size={15} />
                {t('about.showTour')}
              </button>
              <button
                onClick={() => props.onClose()}
                class="rounded-md bg-tertiary px-4 py-2 text-sm font-medium text-secondary hover:bg-hover transition-colors"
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
