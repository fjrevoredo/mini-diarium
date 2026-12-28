import { createMemo, For, Show } from 'solid-js';
import { createAsyncValue } from '../../../lib/createAsyncValue';
import { ChevronUp, ChevronDown } from '@lucide/solid';
import { useI18n } from '../../../i18n';
import { preferences, setPreferences } from '../../../state/preferences';
import type { DateFormatStyle, ToolbarItem, ToolbarItemKey } from '../../../state/preferences';
import type { TabProps } from './shared';
import PreferencesDailyHeadingsSection from './PreferencesDailyHeadingsSection';
import PreferencesFontFamilyField from './PreferencesFontFamilyField';
import { formatDateWithStyle, getTodayString } from '../../../lib/dates';
import { getSpellcheckStatus } from '../../../lib/tauri';
import { openUrlSuppressingFocusLoss } from '../../../lib/dialog';

const SPELLCHECK_SETUP_GUIDE = 'https://fenmark.app/docs/preferences/#spell-check-on-linux';

export default function PreferencesWritingTab(_props: TabProps) {
  const t = useI18n();
  const spellcheckStatus = createAsyncValue(() => preferences().language, getSpellcheckStatus);
  const language = createMemo(() => preferences().language);

  const FIRST_DAY_OPTIONS = createMemo(() => [
    { value: 'null', label: t('prefs.writing.firstDaySystem') },
    { value: '0', label: t('prefs.writing.firstDaySunday') },
    { value: '1', label: t('prefs.writing.firstDayMonday') },
    { value: '2', label: t('prefs.writing.firstDayTuesday') },
    { value: '3', label: t('prefs.writing.firstDayWednesday') },
    { value: '4', label: t('prefs.writing.firstDayThursday') },
    { value: '5', label: t('prefs.writing.firstDayFriday') },
    { value: '6', label: t('prefs.writing.firstDaySaturday') },
  ]);

  // Each option carries a live example rendered in the selected language, so five short
  // translated names carry the whole explanation and re-render when the language changes.
  const DATE_FORMAT_OPTIONS = createMemo(() => {
    const sample = getTodayString();
    const locale = language();
    return (
      [
        ['full', t('prefs.writing.timelineDateFormatFull')],
        ['long', t('prefs.writing.timelineDateFormatLong')],
        ['medium', t('prefs.writing.timelineDateFormatMedium')],
        ['short', t('prefs.writing.timelineDateFormatShort')],
        ['iso', t('prefs.writing.timelineDateFormatIso')],
      ] as const
    ).map(([value, name]) => ({
      value,
      label: `${name} — ${formatDateWithStyle(sample, value, locale)}`,
    }));
  });

  const ITEM_LABELS = createMemo(
    () =>
      ({
        headings: t('prefs.writing.toolbarItem.headings'),
        underline: t('prefs.writing.toolbarItem.underline'),
        strikethrough: t('prefs.writing.toolbarItem.strikethrough'),
        textColor: t('prefs.writing.toolbarItem.textColor'),
        highlightColor: t('prefs.writing.toolbarItem.highlightColor'),
        blockquote: t('prefs.writing.toolbarItem.blockquote'),
        inlineCode: t('prefs.writing.toolbarItem.inlineCode'),
        link: t('prefs.writing.toolbarItem.link'),
        bulletList: t('prefs.writing.toolbarItem.bulletList'),
        orderedList: t('prefs.writing.toolbarItem.orderedList'),
        horizontalRule: t('prefs.writing.toolbarItem.horizontalRule'),
        insertImage: t('prefs.writing.toolbarItem.insertImage'),
        importMarkdown: t('prefs.writing.toolbarItem.importMarkdown'),
        insertTimestamp: t('prefs.writing.toolbarItem.insertTimestamp'),
        dailyHeadings: t('prefs.writing.toolbarItem.dailyHeadings'),
        textDirection: t('prefs.writing.toolbarItem.textDirection'),
        alignment: t('prefs.writing.toolbarItem.alignment'),
        fontFamily: t('prefs.writing.toolbarItem.fontFamily'),
        fontSize: t('prefs.writing.toolbarItem.fontSize'),
        insertExistingImage: t('prefs.writing.toolbarItem.insertExistingImage'),
      }) satisfies Record<ToolbarItemKey, string>,
  );

  const toolbarItems = () => preferences().toolbarItems;

  // Japanese has no bundled dictionary; Chinese is also a Flatpak exception.
  // Neither should receive the generic Flatpak repair advice.
  const spellcheckWarningKey = () => {
    const status = spellcheckStatus.value();
    if (status?.language.startsWith('ja_'))
      return 'prefs.writing.spellcheckDictionaryMissing' as const;
    if (!status?.isFlatpak) return 'prefs.writing.spellcheckDictionaryMissing' as const;
    return status.language === 'zh_CN'
      ? ('prefs.writing.spellcheckDictionaryMissingFlatpakChinese' as const)
      : ('prefs.writing.spellcheckDictionaryMissingFlatpak' as const);
  };

  const setToolbarItems = (items: ToolbarItem[]) => {
    setPreferences({ toolbarItems: items });
  };

  const selectAll = () => {
    setToolbarItems(toolbarItems().map((item) => ({ ...item, enabled: true })));
  };

  const selectNone = () => {
    setToolbarItems(toolbarItems().map((item) => ({ ...item, enabled: false })));
  };

  const moveUp = (i: number) => {
    if (i <= 0) return;
    const arr = [...toolbarItems()];
    [arr[i - 1], arr[i]] = [arr[i], arr[i - 1]];
    setToolbarItems(arr);
  };

  const moveDown = (i: number) => {
    if (i >= toolbarItems().length - 1) return;
    const arr = [...toolbarItems()];
    [arr[i], arr[i + 1]] = [arr[i + 1], arr[i]];
    setToolbarItems(arr);
  };

  const toggleItem = (i: number, enabled: boolean) => {
    setToolbarItems(toolbarItems().map((item, idx) => (idx === i ? { ...item, enabled } : item)));
  };

  return (
    <div
      id="pref-panel-writing"
      role="tabpanel"
      aria-labelledby="pref-tab-writing"
      tabindex={0}
      class="space-y-6 focus:outline-none"
    >
      {/* First Day of Week */}
      <div>
        <label for="pref-first-day" class="block text-sm font-medium text-secondary mb-2">
          {t('prefs.writing.firstDayLabel')}
        </label>
        <select
          id="pref-first-day"
          value={
            preferences().firstDayOfWeek === null ? 'null' : String(preferences().firstDayOfWeek)
          }
          onChange={(e) =>
            setPreferences({
              firstDayOfWeek:
                e.currentTarget.value === 'null' ? null : Number(e.currentTarget.value),
            })
          }
          class="w-full px-3 py-2 border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
        >
          <For each={FIRST_DAY_OPTIONS()}>
            {(option) => <option value={option.value}>{option.label}</option>}
          </For>
        </select>
      </div>

      {/* Allow Future Entries */}
      <div class="space-y-2">
        <div class="flex items-center">
          <input
            type="checkbox"
            id="allow-future"
            checked={preferences().allowFutureEntries}
            onChange={(e) => setPreferences({ allowFutureEntries: e.currentTarget.checked })}
            class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
          />
          <label for="allow-future" class="ml-3 text-sm text-secondary">
            {t('prefs.writing.allowFutureLabel')}
          </label>
        </div>
        <p class="ml-7 text-xs text-tertiary leading-relaxed">
          {t('prefs.writing.allowFutureHint')}
        </p>
      </div>

      {/* Hide Titles */}
      <div class="space-y-2">
        <div class="flex items-center">
          <input
            type="checkbox"
            id="hide-titles"
            checked={preferences().hideTitles}
            onChange={(e) => setPreferences({ hideTitles: e.currentTarget.checked })}
            class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
          />
          <label for="hide-titles" class="ml-3 text-sm text-secondary">
            {t('prefs.writing.hideTitlesLabel')}
          </label>
        </div>
        <p class="ml-7 text-xs text-tertiary leading-relaxed">
          {t('prefs.writing.hideTitlesHint')}
        </p>
      </div>

      {/* Show Entry Timestamps */}
      <div class="space-y-2">
        <div class="flex items-center">
          <input
            type="checkbox"
            id="show-timestamps"
            checked={preferences().showEntryTimestamps}
            onChange={(e) => setPreferences({ showEntryTimestamps: e.currentTarget.checked })}
            class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
          />
          <label for="show-timestamps" class="ml-3 text-sm text-secondary">
            {t('prefs.writing.showTimestampsLabel')}
          </label>
        </div>
        <p class="ml-7 text-xs text-tertiary leading-relaxed">
          {t('prefs.writing.showTimestampsHint')}
        </p>
      </div>

      {/* Enable Spellcheck */}
      <div class="space-y-2">
        <div class="flex items-center">
          <input
            type="checkbox"
            id="enable-spellcheck"
            checked={preferences().enableSpellcheck}
            onChange={(e) => setPreferences({ enableSpellcheck: e.currentTarget.checked })}
            class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
          />
          <label for="enable-spellcheck" class="ml-3 text-sm text-secondary">
            {t('prefs.writing.spellcheckLabel')}
          </label>
        </div>
        <p class="ml-7 text-xs text-tertiary leading-relaxed">
          {t('prefs.writing.spellcheckHint')}
        </p>
        <Show
          when={
            preferences().enableSpellcheck &&
            spellcheckStatus.value()?.dictionaryAvailable === false
          }
        >
          <p class="ml-7 text-xs text-amber-600 dark:text-amber-400 leading-relaxed" role="alert">
            {t(spellcheckWarningKey())}
          </p>
          <button
            type="button"
            class="ml-7 text-xs text-blue-500 hover:underline focus:outline-none focus:ring-2 focus:ring-blue-500"
            onClick={() => openUrlSuppressingFocusLoss(SPELLCHECK_SETUP_GUIDE)}
          >
            {t('prefs.writing.spellcheckDictionaryHelp')}
          </button>
        </Show>
      </div>

      {/* Toolbar Items */}
      <div>
        <div class="flex items-center justify-between mb-1">
          <label class="block text-sm font-medium text-secondary">
            {t('prefs.writing.toolbarItemsLabel')}
          </label>
          <div class="flex gap-3">
            <button type="button" onClick={selectAll} class="text-xs text-blue-500 hover:underline">
              {t('prefs.writing.toolbarItemSelectAll')}
            </button>
            <button
              type="button"
              onClick={selectNone}
              class="text-xs text-blue-500 hover:underline"
            >
              {t('prefs.writing.toolbarItemSelectNone')}
            </button>
          </div>
        </div>
        <p class="text-xs text-tertiary leading-relaxed mb-3">
          {t('prefs.writing.toolbarItemsHint')}
        </p>
        <div class="border border-primary rounded-md divide-y divide-primary">
          <For each={toolbarItems()}>
            {(item, index) => (
              <div class="flex items-center gap-2 px-3 py-2">
                <div class="flex flex-col">
                  <button
                    type="button"
                    disabled={index() === 0}
                    onClick={() => moveUp(index())}
                    class="p-0.5 text-tertiary hover:text-primary disabled:opacity-30 disabled:cursor-not-allowed"
                    aria-label={t('prefs.writing.toolbarItemMoveUp')}
                  >
                    <ChevronUp size={12} />
                  </button>
                  <button
                    type="button"
                    disabled={index() === toolbarItems().length - 1}
                    onClick={() => moveDown(index())}
                    class="p-0.5 text-tertiary hover:text-primary disabled:opacity-30 disabled:cursor-not-allowed"
                    aria-label={t('prefs.writing.toolbarItemMoveDown')}
                  >
                    <ChevronDown size={12} />
                  </button>
                </div>
                <input
                  type="checkbox"
                  id={`toolbar-item-${item.key}`}
                  checked={item.enabled}
                  onChange={(e) => toggleItem(index(), e.currentTarget.checked)}
                  class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
                />
                <label
                  for={`toolbar-item-${item.key}`}
                  class="ml-1 text-sm text-secondary cursor-pointer flex-1"
                >
                  {ITEM_LABELS()[item.key]}
                </label>
              </div>
            )}
          </For>
        </div>
      </div>

      <PreferencesDailyHeadingsSection />

      {/* Editor Font Size */}
      <div>
        <div class="flex items-center justify-between mb-2">
          <label for="editor-font-size" class="text-sm font-medium text-secondary">
            {t('prefs.writing.fontSizeLabel')}
          </label>
          <span class="text-sm text-tertiary">
            {preferences().editorFontSize} {t('prefs.writing.fontSizePxSuffix')}
          </span>
        </div>
        <input
          type="range"
          id="editor-font-size"
          min="12"
          max="24"
          step="1"
          value={preferences().editorFontSize}
          onInput={(e) =>
            setPreferences({
              editorFontSize: Math.min(24, Math.max(12, Number(e.currentTarget.value))),
            })
          }
          class="w-full accent-blue-500"
        />
        <div class="flex justify-between mt-1">
          <span class="text-xs text-tertiary">{t('prefs.writing.fontSizeMin')}</span>
          <span class="text-xs text-tertiary">{t('prefs.writing.fontSizeMax')}</span>
        </div>
      </div>

      <PreferencesFontFamilyField
        value={preferences().editorFontFamily ?? ''}
        onChange={(value) => setPreferences({ editorFontFamily: value || null })}
      />

      {/* Timeline */}
      <div>
        <h3 class="text-sm font-medium text-primary mb-3">{t('prefs.writing.timelineTitle')}</h3>

        <label
          for="pref-timeline-date-format"
          class="block text-sm font-medium text-secondary mb-2"
        >
          {t('prefs.writing.timelineDateFormatLabel')}
        </label>
        <select
          id="pref-timeline-date-format"
          value={preferences().timelineDateFormat}
          onChange={(e) =>
            setPreferences({ timelineDateFormat: e.currentTarget.value as DateFormatStyle })
          }
          class="w-full px-3 py-2 border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
        >
          <For each={DATE_FORMAT_OPTIONS()}>
            {(option) => <option value={option.value}>{option.label}</option>}
          </For>
        </select>
        <p class="mt-2 text-xs text-tertiary leading-relaxed">
          {t('prefs.writing.timelineDateFormatHint')}
        </p>

        <div class="space-y-2 mt-6">
          <div class="flex items-center">
            <input
              type="checkbox"
              id="show-timeline-preview"
              checked={preferences().showTimelinePreview}
              onChange={(e) => setPreferences({ showTimelinePreview: e.currentTarget.checked })}
              class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
            />
            <label for="show-timeline-preview" class="ml-3 text-sm text-secondary">
              {t('prefs.writing.timelinePreviewLabel')}
            </label>
          </div>
          <p class="ml-7 text-xs text-tertiary leading-relaxed">
            {t('prefs.writing.timelinePreviewHint')}
          </p>
        </div>

        <div class="space-y-2 mt-4">
          <div class="flex items-center">
            <input
              type="checkbox"
              id="show-timeline-tags"
              checked={preferences().showTimelineTags}
              onChange={(e) => setPreferences({ showTimelineTags: e.currentTarget.checked })}
              class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
            />
            <label for="show-timeline-tags" class="ml-3 text-sm text-secondary">
              {t('prefs.writing.timelineTagsLabel')}
            </label>
          </div>
          <p class="ml-7 text-xs text-tertiary leading-relaxed">
            {t('prefs.writing.timelineTagsHint')}
          </p>
        </div>
      </div>
    </div>
  );
}
