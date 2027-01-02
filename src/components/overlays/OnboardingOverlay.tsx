import { createSignal, createEffect, createMemo, onSettled, Show, flush } from 'solid-js';
import { openUrlSuppressingFocusLoss } from '../../lib/dialog';
import { Minimize2, HelpCircle } from '@lucide/solid';
import { useI18n, type T } from '../../i18n';
import { setIsPreferencesOpen, setIsImportOpen } from '../../state/ui';
import {
  onboardingMode,
  onboardingStep,
  nextStep,
  prevStep,
  minimizeOnboarding,
  expandOnboarding,
  dismissOnboarding,
} from '../../state/onboarding';

type ArrowSide = 'left' | 'right' | 'top' | 'bottom';

type I18nKey = Parameters<T>[0];

interface StepDef {
  titleKey: I18nKey;
  bodyKey: I18nKey;
  actionKey: I18nKey;
  onAction: () => void;
  targetSelector: string | null;
}

interface CardPosition {
  top: number;
  left: number;
  arrowSide: ArrowSide;
  arrowPercent: number;
}

interface SpotlightRect {
  top: number;
  left: number;
  width: number;
  height: number;
}

const CARD_W = 320;
const CARD_H = 210;
const GAP = 14;
const PADDING = 10;
const SPOTLIGHT_PAD = 6;

function clampPercent(p: number) {
  return Math.max(0.12, Math.min(0.88, p));
}

function computePositions(rect: DOMRect): { card: CardPosition; spotlight: SpotlightRect } {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;

  const spotlight: SpotlightRect = {
    top: rect.top - SPOTLIGHT_PAD,
    left: rect.left - SPOTLIGHT_PAD,
    width: rect.width + SPOTLIGHT_PAD * 2,
    height: rect.height + SPOTLIGHT_PAD * 2,
  };

  const clampLeft = (x: number) => Math.max(PADDING, Math.min(vw - CARD_W - PADDING, x));
  const clampTop = (y: number) => Math.max(PADDING, Math.min(vh - CARD_H - PADDING, y));

  // Try below
  if (rect.bottom + GAP + CARD_H <= vh - PADDING) {
    const left = clampLeft(cx - CARD_W / 2);
    return {
      spotlight,
      card: {
        top: rect.bottom + GAP,
        left,
        arrowSide: 'top',
        arrowPercent: clampPercent((cx - left) / CARD_W),
      },
    };
  }
  // Try above
  if (rect.top - GAP - CARD_H >= PADDING) {
    const left = clampLeft(cx - CARD_W / 2);
    const top = rect.top - GAP - CARD_H;
    return {
      spotlight,
      card: { top, left, arrowSide: 'bottom', arrowPercent: clampPercent((cx - left) / CARD_W) },
    };
  }
  // Try right
  if (rect.right + GAP + CARD_W <= vw - PADDING) {
    const top = clampTop(cy - CARD_H / 2);
    return {
      spotlight,
      card: {
        top,
        left: rect.right + GAP,
        arrowSide: 'left',
        arrowPercent: clampPercent((cy - top) / CARD_H),
      },
    };
  }
  // Fallback: left
  const top = clampTop(cy - CARD_H / 2);
  const left = Math.max(PADDING, rect.left - GAP - CARD_W);
  return {
    spotlight,
    card: { top, left, arrowSide: 'right', arrowPercent: clampPercent((cy - top) / CARD_H) },
  };
}

function centeredPosition(): CardPosition {
  return {
    top: window.innerHeight / 2 - CARD_H / 2,
    left: window.innerWidth / 2 - CARD_W / 2,
    arrowSide: 'top',
    arrowPercent: 0.5,
  };
}

export default function OnboardingTour() {
  const t = useI18n();
  const [popoverOpen, setPopoverOpen] = createSignal(false);
  const [cardPos, setCardPos] = createSignal<CardPosition>(centeredPosition());
  const [spotlightRect, setSpotlightRect] = createSignal<SpotlightRect | null>(null);

  // Plain const — keys are static strings; translation happens at render via t()
  const steps: StepDef[] = [
    {
      titleKey: 'onboarding.tip_toolbar_title',
      bodyKey: 'onboarding.tip_toolbar_body',
      actionKey: 'onboarding.tip_toolbar_action',
      onAction: () => setIsPreferencesOpen(true),
      targetSelector: '[data-tour-target="toolbar"]',
    },
    {
      titleKey: 'onboarding.tip_import_title',
      bodyKey: 'onboarding.tip_import_body',
      actionKey: 'onboarding.tip_import_action',
      onAction: () => setIsImportOpen(true),
      // The "⋮" overflow-menu trigger, which owns Import since the native menu was
      // reduced to Preferences + Quit (TODO-0065). It always renders, so no fallback
      // hint is needed for a native menu bar that no longer holds this action.
      targetSelector: '[data-tour-target="import"]',
    },
    {
      titleKey: 'onboarding.tip_docs_title',
      bodyKey: 'onboarding.tip_docs_body',
      actionKey: 'onboarding.tip_docs_action',
      onAction: () => openUrlSuppressingFocusLoss('https://fenmark.app/docs/'),
      targetSelector: '[data-tour-target="about"]',
    },
  ];

  const total = steps.length;
  const step = () => steps[onboardingStep()];
  const isLast = () => onboardingStep() === total - 1;

  const measure = () => {
    const stepDef = steps[onboardingStep()];

    // DOM element target
    if (stepDef.targetSelector) {
      const el = document.querySelector(stepDef.targetSelector);
      if (el) {
        const { card, spotlight } = computePositions(el.getBoundingClientRect());
        flush(() => {
          setCardPos(card);
          setSpotlightRect(spotlight);
        });
        return;
      }
    }

    // No target at all — center the card
    flush(() => {
      setSpotlightRect(null);
      setCardPos(centeredPosition());
    });
  };

  createEffect(
    () => ({ mode: onboardingMode(), step: onboardingStep() }),
    ({ mode }) => {
      if (mode !== 'tour') return;
      const id = requestAnimationFrame(measure);
      return () => cancelAnimationFrame(id);
    },
  );

  onSettled(() => {
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  });

  return (
    <>
      {/* Tour overlay */}
      <Show when={onboardingMode() === 'tour'}>
        {/* Spotlight: box-shadow creates the dark overlay with a transparent hole over the target */}
        <Show
          when={spotlightRect() !== null}
          fallback={
            <div
              class="pointer-events-none fixed inset-0 z-50"
              style={{ 'background-color': 'var(--tour-overlay-bg)' }}
            />
          }
        >
          <div
            class="pointer-events-none fixed z-50"
            style={{
              top: `${spotlightRect()!.top}px`,
              left: `${spotlightRect()!.left}px`,
              width: `${spotlightRect()!.width}px`,
              height: `${spotlightRect()!.height}px`,
              'box-shadow': '0 0 0 9999px var(--tour-overlay-bg)',
              outline: '2px solid rgba(255,255,255,0.18)',
              'border-radius': '4px',
            }}
          />
        </Show>

        {/* Card — positioned via inline top/left */}
        <div
          class="fixed z-50 w-80 rounded-lg p-5 bg-primary"
          style={{
            top: `${cardPos().top}px`,
            left: `${cardPos().left}px`,
            'box-shadow': 'var(--shadow-lg)',
          }}
        >
          <Show when={spotlightRect() !== null}>
            <Arrow side={cardPos().arrowSide} percent={cardPos().arrowPercent} />
          </Show>
          <div class="mb-3 flex items-center justify-between">
            <span class="text-xs font-medium text-tertiary">
              {onboardingStep() + 1} / {total}
            </span>
            <button
              onClick={minimizeOnboarding}
              class="rounded p-1 transition-colors hover:bg-hover"
              aria-label={t('onboarding.minimize')}
            >
              <Minimize2 size={14} class="text-tertiary" />
            </button>
          </div>
          <p class="mb-1 text-sm font-semibold text-primary">{t(step().titleKey)}</p>
          <p class="mb-3 text-sm text-secondary">{t(step().bodyKey)}</p>
          <button
            onClick={() => step().onAction()}
            class="text-interactive mb-4 block text-xs font-medium hover:underline"
          >
            {t(step().actionKey)}
          </button>
          <div class="flex items-center justify-between">
            <button
              onClick={prevStep}
              disabled={onboardingStep() === 0}
              class="text-xs transition-colors text-secondary disabled:opacity-40 hover:text-primary"
            >
              {t('onboarding.back')}
            </button>
            <button
              data-testid="onboarding-next-btn"
              onClick={() => nextStep(total)}
              class="interactive-primary rounded-md px-3 py-1.5 text-xs font-medium"
            >
              {isLast() ? t('onboarding.done') : t('onboarding.next')}
            </button>
          </div>
        </div>
      </Show>

      {/* Floating help icon (minimized state) */}
      <Show when={onboardingMode() === 'minimized'}>
        <div class="fixed bottom-4 right-4 z-50">
          <Show when={popoverOpen()}>
            <div
              class="absolute bottom-14 right-0 w-64 rounded-lg p-4 bg-primary"
              style={{ 'box-shadow': 'var(--shadow-lg)' }}
            >
              <p class="mb-1 text-sm font-semibold text-primary">{t('onboarding.title')}</p>
              <p class="mb-3 text-xs text-secondary">{t('onboarding.popoverHint')}</p>
              <div class="flex gap-2">
                <button
                  onClick={() => {
                    setPopoverOpen(false);
                    expandOnboarding();
                  }}
                  class="flex-1 rounded py-1.5 text-xs font-medium transition-colors bg-tertiary text-secondary hover:bg-hover"
                >
                  {t('onboarding.resumeTour')}
                </button>
                <button
                  onClick={dismissOnboarding}
                  class="interactive-primary flex-1 rounded py-1.5 text-xs font-medium"
                >
                  {t('onboarding.dismiss')}
                </button>
              </div>
            </div>
          </Show>
          <button
            onClick={() => setPopoverOpen((p) => !p)}
            class="interactive-primary h-10 w-10 flex items-center justify-center rounded-full shadow-lg"
            aria-label={t('onboarding.helpAria')}
          >
            <HelpCircle size={20} />
          </button>
        </div>
      </Show>
    </>
  );
}

function Arrow(props: { side: ArrowSide; percent: number }) {
  const pos = createMemo(() => {
    const pct = `${props.percent * 100}%`;
    const map: Record<ArrowSide, Record<string, string>> = {
      top: { top: '-7px', left: pct, transform: 'translateX(-50%) rotate(45deg)' },
      bottom: { bottom: '-7px', left: pct, transform: 'translateX(-50%) rotate(45deg)' },
      left: { left: '-7px', top: pct, transform: 'translateY(-50%) rotate(45deg)' },
      right: { right: '-7px', top: pct, transform: 'translateY(-50%) rotate(45deg)' },
    };
    return map[props.side];
  });
  return <div class="absolute h-4 w-4 rounded-sm bg-primary" style={pos()} />;
}
