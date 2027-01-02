import { For, Show, createMemo } from 'solid-js';
import { createAsyncValue } from '../../../lib/createAsyncValue';
import { useI18n } from '../../../i18n';
import { customFontsVersion } from '../../../state/fonts';
import { listBundledFonts, listCustomFonts } from '../../../lib/tauri';

interface PreferencesFontFamilyFieldProps {
  value: string;
  onChange: (value: string) => void;
}

export default function PreferencesFontFamilyField(props: PreferencesFontFamilyFieldProps) {
  const t = useI18n();
  const bundledFonts = createAsyncValue(() => true, listBundledFonts);
  const customFonts = createAsyncValue(customFontsVersion, () => listCustomFonts());
  const selectableCustomFonts = createMemo(() =>
    (customFonts.value() ?? []).filter((font) => font.has_regular),
  );

  return (
    <div>
      <label for="editor-font-family" class="mb-2 block text-sm font-medium text-secondary">
        {t('prefs.writing.fontFamilyLabel')}
      </label>
      <select
        id="editor-font-family"
        data-testid="editor-font-family-select"
        onChange={(e) => props.onChange(e.currentTarget.value)}
        disabled={bundledFonts.loading() || customFonts.loading()}
        class="w-full border rounded-md px-3 py-2 bg-primary text-primary border-primary focus:border-transparent focus:outline-none focus:ring-2 focus:ring-blue-500"
      >
        <option value="" selected={props.value === ''}>
          {t('prefs.writing.fontFamilySystemDefault')}
        </option>
        <For each={bundledFonts.value() ?? []}>
          {(font) => (
            <option value={font} selected={props.value === font}>
              {font}
            </option>
          )}
        </For>
        <Show when={selectableCustomFonts().length > 0}>
          <optgroup label={t('prefs.writing.customFontsGroupLabel')}>
            <For each={selectableCustomFonts()}>
              {(font) => (
                <option value={font.family} selected={props.value === font.family}>
                  {font.family}
                </option>
              )}
            </For>
          </optgroup>
        </Show>
      </select>
      <p class="mt-1 text-xs leading-relaxed text-tertiary">{t('prefs.writing.fontFamilyHint')}</p>
      <p class="mt-1 text-xs leading-relaxed text-tertiary">
        {t('prefs.writing.fontFamilyCustomFontsNote')}
      </p>
    </div>
  );
}
