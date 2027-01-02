import { createSignal, createEffect, For } from 'solid-js';
import type { JSX } from '@solidjs/web';
import { Dialog } from '../ui/Dialog';
import { getVersion } from '@tauri-apps/api/app';
import { useI18n } from '../../i18n';
import { X, Bug, Lightbulb, Mail, MessageSquare } from '@lucide/solid';
import { openUrlSuppressingFocusLoss } from '../../lib/dialog';
import {
  ANONYMOUS_FEEDBACK_URL,
  BUG_REPORT_URL,
  FEATURE_REQUEST_URL,
  buildFeedbackMailto,
} from '../../lib/feedback-links';

interface FeedbackOverlayProps {
  isOpen: boolean;
  onClose: () => void;
}

interface FeedbackOption {
  testId: string;
  icon: () => JSX.Element;
  label: string;
  hint: string;
  url: () => string;
}

export default function FeedbackOverlay(props: FeedbackOverlayProps) {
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

  const options = (): FeedbackOption[] => [
    {
      testId: 'feedback-bug',
      icon: () => <Bug size={18} />,
      label: t('feedback.reportBug'),
      hint: t('feedback.reportBugHint'),
      url: () => BUG_REPORT_URL,
    },
    {
      testId: 'feedback-feature',
      icon: () => <Lightbulb size={18} />,
      label: t('feedback.suggestFeature'),
      hint: t('feedback.suggestFeatureHint'),
      url: () => FEATURE_REQUEST_URL,
    },
    {
      testId: 'feedback-anonymous',
      icon: () => <MessageSquare size={18} />,
      label: t('feedback.sendAnonymous'),
      hint: t('feedback.sendAnonymousHint'),
      url: () => ANONYMOUS_FEEDBACK_URL,
    },
    {
      testId: 'feedback-email',
      icon: () => <Mail size={18} />,
      label: t('feedback.emailDeveloper'),
      hint: t('feedback.emailDeveloperHint'),
      url: () => buildFeedbackMailto(version()),
    },
  ];

  return (
    <Dialog open={props.isOpen} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid="feedback-overlay"
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 max-h-full max-w-sm w-full overflow-y-auto rounded-lg p-6 bg-primary"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
          >
            {/* Title row */}
            <div class="mb-4 flex items-center justify-between">
              <Dialog.Title class="text-lg font-semibold text-primary">
                {t('feedback.title')}
              </Dialog.Title>
              <Dialog.CloseButton
                class="rounded-md p-1 transition-colors hover:bg-hover"
                aria-label={t('feedback.closeAria')}
              >
                <X size={20} class="text-tertiary" />
              </Dialog.CloseButton>
            </div>

            <Dialog.Description class="mb-4 text-sm text-secondary">
              {t('feedback.intro')}
            </Dialog.Description>

            {/* One row per channel: label plus where it takes the user */}
            <div class="mb-4 flex flex-col gap-2">
              <For each={options()}>
                {(option) => (
                  <button
                    data-testid={option.testId}
                    onClick={() => openUrlSuppressingFocusLoss(option.url())}
                    class="flex items-start gap-3 border rounded-lg px-4 py-3 text-left transition-colors text-secondary border-primary hover:bg-hover hover:text-primary"
                  >
                    <span class="mt-0.5 shrink-0">{option.icon()}</span>
                    <span class="flex flex-col">
                      <span class="text-sm font-medium text-primary">{option.label}</span>
                      <span class="text-xs text-tertiary">{option.hint}</span>
                    </span>
                  </button>
                )}
              </For>
            </div>

            <p class="mb-6 text-xs text-tertiary">{t('feedback.privacyNote')}</p>

            <div class="flex justify-end">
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
