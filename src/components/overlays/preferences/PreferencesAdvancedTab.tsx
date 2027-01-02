import { createSignal, createEffect, Show, For } from 'solid-js';
import { openUrlSuppressingFocusLoss, save } from '../../../lib/dialog';
import { FEATURE_FLAGS, isFeatureEnabled, setFeatureFlag } from '../../../state/feature-flags';
import { buildClientState } from '../../../lib/debug-dump-payload';
import { getActiveTheme } from '../../../lib/theme';
import {
  saveThemeOverrides,
  applyThemeOverrides,
  resetThemeOverrides,
  getThemeOverridesJson,
  parseOverridesJson,
} from '../../../lib/theme-overrides';
import * as tauri from '../../../lib/tauri';
import type { WordCountRecalculationResult } from '../../../lib/tauri';
import { mapTauriError } from '../../../lib/errors';
import { useI18n } from '../../../i18n';
import type { TabProps } from './shared';
import PreferencesCustomFontsSection from './PreferencesCustomFontsSection';

export default function PreferencesAdvancedTab(props: TabProps) {
  const t = useI18n();

  // Theme overrides state
  const [localOverridesJson, setLocalOverridesJson] = createSignal('{}');
  const [overridesParseError, setOverridesParseError] = createSignal<string | null>(null);

  // Debug dump state
  const [dumpGenerating, setDumpGenerating] = createSignal(false);
  const [dumpStatus, setDumpStatus] = createSignal<'idle' | 'success' | 'error'>('idle');
  const [dumpError, setDumpError] = createSignal('');

  // Word count recalculation state
  const [recalcRunning, setRecalcRunning] = createSignal(false);
  const [recalcResult, setRecalcResult] = createSignal<WordCountRecalculationResult | null>(null);
  const [recalcError, setRecalcError] = createSignal('');

  createEffect(props.isOpen, (isOpen) => {
    if (isOpen) {
      setLocalOverridesJson(getThemeOverridesJson());
      setOverridesParseError(null);
      setDumpGenerating(false);
      setDumpStatus('idle');
      setDumpError('');
      setRecalcRunning(false);
      setRecalcResult(null);
      setRecalcError('');
    }
  });

  const handleOverridesInput = (nextJson: string) => {
    setLocalOverridesJson(nextJson);
    const parsed = parseOverridesJson(nextJson);
    if (parsed === null) {
      setOverridesParseError(t('prefs.advanced.overridesParseError'));
      return;
    }
    saveThemeOverrides(parsed);
    applyThemeOverrides(getActiveTheme());
    setOverridesParseError(null);
  };

  const handleResetOverrides = () => {
    resetThemeOverrides();
    setLocalOverridesJson('{}');
    setOverridesParseError(null);
  };

  const handleGenerateDebugDump = async () => {
    setDumpGenerating(true);
    setDumpStatus('idle');
    setDumpError('');
    try {
      const filePath = await save({
        defaultPath: `mini-diarium-debug-${Date.now()}.json`,
        filters: [{ name: 'JSON Files', extensions: ['json'] }],
      });
      if (!filePath) {
        setDumpGenerating(false);
        return;
      }
      await tauri.generateDebugDump(filePath, JSON.stringify(buildClientState()));
      setDumpStatus('success');
    } catch (err) {
      setDumpError(mapTauriError(err, t));
      setDumpStatus('error');
    } finally {
      setDumpGenerating(false);
    }
  };

  const handleRecalculateWordCounts = async () => {
    setRecalcRunning(true);
    setRecalcResult(null);
    setRecalcError('');
    try {
      const result = await tauri.recalculateWordCounts();
      setRecalcResult(result);
    } catch (err) {
      // recalculate_all_word_counts's own failure paths ("BEGIN failed: …", "COMMIT
      // failed: …", "Failed to update word count: …") wrap a raw rusqlite Display string
      // that mapTauriError's pattern table does not recognize and would otherwise pass
      // through verbatim. Every other failure (e.g. "Journal must be unlocked") is a
      // canonical string mapTauriError already localizes.
      const raw = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
      setRecalcError(
        /^(BEGIN|COMMIT) failed:|^Failed to update word count:/.test(raw)
          ? t('prefs.advanced.recalculateError')
          : mapTauriError(err, t),
      );
    } finally {
      setRecalcRunning(false);
    }
  };

  return (
    <div
      id="pref-panel-advanced"
      role="tabpanel"
      aria-labelledby="pref-tab-advanced"
      tabindex={0}
      class="space-y-6 focus:outline-none"
    >
      {/* Theme Overrides */}
      <div>
        <h3 class="mb-3 text-sm font-medium text-primary">
          {t('prefs.advanced.themeOverridesTitle')}
        </h3>
        <p class="mb-3 text-xs leading-relaxed text-tertiary">
          {t('prefs.advanced.themeOverridesHint')}{' '}
          <button
            type="button"
            class="text-xs underline text-tertiary focus:outline-none hover:text-primary"
            onClick={() => openUrlSuppressingFocusLoss('https://fenmark.app/docs/preferences/')}
          >
            {t('prefs.advanced.seeUserGuide')}
          </button>
        </p>
        <textarea
          rows="6"
          class="w-full resize-y border rounded-md p-2 text-xs font-mono bg-tertiary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
          value={localOverridesJson()}
          onInput={(e) => handleOverridesInput(e.currentTarget.value)}
          spellcheck={false}
        />
        <Show when={overridesParseError() !== null}>
          <p class="mt-1 text-xs text-error">{overridesParseError()}</p>
        </Show>
        <div class="mt-2 flex gap-2">
          <button
            type="button"
            onClick={handleResetOverrides}
            class="interactive-destructive rounded-md px-3 py-1.5 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-red-500"
          >
            {t('prefs.advanced.resetToDefault')}
          </button>
        </div>
      </div>
      <div class="mt-4 border-t pt-4 border-primary">
        <h3 class="mb-3 text-sm font-medium text-primary">
          {t('prefs.advanced.diagnosticsTitle')}
        </h3>
        <p class="mb-3 text-xs leading-relaxed text-tertiary">
          {t('prefs.advanced.diagnosticsHint')}
        </p>
        <div class="space-y-2">
          <button
            type="button"
            onClick={handleGenerateDebugDump}
            disabled={dumpGenerating()}
            class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
          >
            {dumpGenerating() ? t('prefs.advanced.generating') : t('prefs.advanced.generateDump')}
          </button>
          <Show when={dumpStatus() === 'success'}>
            <p class="text-sm text-success">{t('prefs.advanced.dumpSuccess')}</p>
          </Show>
          <Show when={dumpStatus() === 'error'}>
            <p class="text-sm text-error">{dumpError()}</p>
          </Show>
        </div>
      </div>
      <div class="mt-4 border-t pt-4 border-primary">
        <h3 class="mb-3 text-sm font-medium text-primary">
          {t('prefs.advanced.recalculateTitle')}
        </h3>
        <p class="mb-3 text-xs leading-relaxed text-tertiary">
          {t('prefs.advanced.recalculateHint')}
        </p>
        <div class="space-y-2">
          <button
            type="button"
            onClick={handleRecalculateWordCounts}
            disabled={recalcRunning()}
            class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
          >
            {recalcRunning()
              ? t('prefs.advanced.recalculating')
              : t('prefs.advanced.recalculateButton')}
          </button>
          <Show when={recalcResult() !== null}>
            <p class="text-sm text-success">
              {t(
                recalcResult()!.scanned === 1
                  ? 'prefs.advanced.recalculateSummary_one'
                  : 'prefs.advanced.recalculateSummary_other',
                { scanned: recalcResult()!.scanned, updated: recalcResult()!.updated },
              )}
              <Show when={recalcResult()!.skipped_locked > 0}>
                {' '}
                {t(
                  recalcResult()!.skipped_locked === 1
                    ? 'prefs.advanced.recalculateSkippedLocked_one'
                    : 'prefs.advanced.recalculateSkippedLocked_other',
                  { count: recalcResult()!.skipped_locked },
                )}
              </Show>
            </p>
          </Show>
          <Show when={recalcError() !== ''}>
            <p class="text-sm text-error">{recalcError()}</p>
          </Show>
        </div>
      </div>
      <div class="mt-4 border-t pt-4 border-primary">
        <PreferencesCustomFontsSection />
      </div>
      {/* Experimental features — rendered from the FEATURE_FLAGS registry, and hidden
          entirely while that registry is empty (the state since `inAppMenu` graduated
          in TODO-0065) so users never see an empty group. */}
      <Show when={FEATURE_FLAGS.length > 0}>
        <div class="mt-4 border-t pt-4 border-primary">
          <h3 class="mb-3 text-sm font-medium text-primary">
            {t('prefs.advanced.experimentalTitle')}
          </h3>
          <p class="mb-3 text-xs leading-relaxed text-tertiary">
            {t('prefs.advanced.experimentalHint')}
          </p>
          <div class="space-y-2">
            <For each={FEATURE_FLAGS}>
              {(def) => (
                <label class="flex items-center gap-3">
                  <input
                    type="checkbox"
                    checked={isFeatureEnabled(def.flag)}
                    onChange={(e) => setFeatureFlag(def.flag, e.currentTarget.checked)}
                    class="h-4 w-4 rounded text-blue-600 border-primary focus:ring-blue-500"
                  />
                  <span class="text-sm text-secondary">{t(def.labelKey)}</span>
                </label>
              )}
            </For>
          </div>
        </div>
      </Show>
    </div>
  );
}
