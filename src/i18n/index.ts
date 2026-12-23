import { translator, flatten } from '@solid-primitives/i18n';
import { createSignal, createContext, useContext, createComponent } from 'solid-js';
import type { JSX } from '@solidjs/web';
import en from './locales/en';
import esLocale from './locales/es.json';
import deLocale from './locales/de.json';
import itLocale from './locales/it.json';
import frLocale from './locales/fr.json';
import hiLocale from './locales/hi.json';
import jaLocale from './locales/ja.json';
import ptBRLocale from './locales/pt-BR.json';
import ruLocale from './locales/ru.json';
import zhCNLocale from './locales/zh-CN.json';

// Pre-flatten the English dictionary once at module load time.
// flatten() converts the nested object to dot-notation keys so the translator
// can look up e.g. 'auth.picker.empty' without deep traversal.
const flatEn = flatten(en);
type FlatEn = typeof flatEn;

// Reactive locale signal — starts with English flat dict.
// When a new locale is loaded, update this signal to switch all t() calls.
const [activeLocaleDict, setActiveLocaleDict] = createSignal(flatEn);
let currentLocaleDict = flatEn;

// Pre-flatten community locale files once at module load time.
const localeMap: Record<string, FlatEn> = {
  en: flatEn,
  es: flatten(esLocale as unknown as typeof en) as FlatEn,
  de: flatten(deLocale as unknown as typeof en) as FlatEn,
  it: flatten(itLocale as unknown as typeof en) as FlatEn,
  fr: flatten(frLocale as unknown as typeof en) as FlatEn,
  hi: flatten(hiLocale as unknown as typeof en) as FlatEn,
  ja: flatten(jaLocale as unknown as typeof en) as FlatEn,
  // pt-BR uses a BCP 47 region tag, so the key must be a quoted string.
  'pt-BR': flatten(ptBRLocale as unknown as typeof en) as FlatEn,
  ru: flatten(ruLocale as unknown as typeof en) as FlatEn,
  // zh-CN uses a BCP 47 region tag, so the key must be a quoted string.
  'zh-CN': flatten(zhCNLocale as unknown as typeof en) as FlatEn,
};

// Switch the active locale. Falls back to English for unknown codes.
export function setLocale(code: string): void {
  currentLocaleDict = localeMap[code] ?? flatEn;
  setActiveLocaleDict(currentLocaleDict);
}

// T is the typed translator function: t(key, params?) → string (never undefined).
// The raw @solid-primitives/i18n translator returns string | undefined for
// safety, but since en.ts is the source of truth all keys are always present.
// Wrapping here removes the undefined so call sites don't need non-null assertions.
export type T = (key: keyof FlatEn, params?: Record<string, string | number>) => string;

// The first argument to translator() must be a reactive getter (() => dict),
// not a plain dict — this is required by @solid-primitives/i18n for Solid
// reactivity. Passing the signal accessor means all t(key) calls inside JSX
// are reactive: when activeLocaleDict changes, affected components re-render.
// eslint-disable-next-line solid/reactivity -- activeLocaleDict is a reactive getter passed to translator(); the library calls it inside its own tracking scope, so reactivity is preserved even though ESLint can't see the internal call site
const _rawT = translator(() => {
  activeLocaleDict();
  return currentLocaleDict;
}, fillTemplate);

// Wrap the raw translator so T always returns string.
// Falls back to the key name if a key is somehow missing (aids debugging).
function wrapTranslator(): T {
  // Cast through unknown because the raw translator types its return as the union
  // of all dict values (including nested objects for intermediate keys). At runtime
  // only leaf string values are reachable via keyof FlatEn.
  return (key, params) => (_rawT(key, params) as string | undefined) ?? String(key);
}

/**
 * Replaces each `{{ name }}` in one pass. A value goes in unchanged, also when it contains `$` or
 * text such as `{{ version }}`: values can come from a plugin script.
 */
function fillTemplate(template: string, params?: Record<string, unknown>): string {
  if (!params) return template;
  return template.replace(/\{\{\s*(\w+)\s*\}\}/g, (placeholder, name: string) =>
    name in params ? String(params[name]) : placeholder,
  );
}

// Exported so that unit tests can exercise the translator directly without
// rendering a component tree.
export const defaultT: T = wrapTranslator();

const I18nContext = createContext<T>(defaultT);

export function I18nProvider(props: { children: JSX.Element }) {
  // createComponent avoids JSX in this .ts file while providing identical
  // behaviour to <I18nContext value={defaultT}>{children}</I18nContext>.
  return createComponent(I18nContext, {
    value: defaultT,
    get children() {
      return props.children;
    },
  });
}

export function useI18n(): T {
  return useContext(I18nContext);
}
