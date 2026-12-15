import { createMemo, createSignal, For, onCleanup, onSettled, Show, untrack } from 'solid-js';
import { ChevronDown, ChevronUp, Plus, X } from '@lucide/solid';
import { useI18n } from '../../../i18n';
import { createImmediateValue } from '../../../lib/createImmediateValue';
import {
  DAILY_HEADING_SHORTCUTS,
  MAX_DAILY_HEADINGS,
  MAX_DAILY_HEADING_CHARS,
} from '../../../lib/daily-headings';
import { mapTauriError } from '../../../lib/errors';
import { createLogger } from '../../../lib/logger';
import { getModKeyLabel } from '../../../lib/mod-key';
import { editorSession } from '../../../state/editorSession';
import {
  dailyHeadings,
  dailyHeadingsStatus,
  loadDailyHeadings,
  saveDailyHeadings,
} from '../../../state/templates';

const log = createLogger('DailyHeadings');

interface Row {
  text: () => string;
  setText: (value: string) => void;
  isNew: boolean;
}

function createRow(initial: string, isNew = false): Row {
  const [text, setText] = createImmediateValue<string>(initial);
  return { text, setText, isNew };
}

/** A pasted tab, line separator or other control character becomes a space: the backend refuses them. */
function normalize(text: string): string {
  return text.replace(/[\p{Cc}\u2028\u2029]+/gu, ' ').trim();
}

function HeadingList(props: { session: string }) {
  const t = useI18n();
  // Each save belongs to the journal that was open when the list was shown.
  // eslint-disable-next-line solid/reactivity -- read once on purpose, see above
  const session = props.session;
  const [rows, setRows] = createImmediateValue<readonly Row[]>(
    untrack(() => dailyHeadings().map((text) => createRow(text))),
  );
  const [error, setError] = createSignal<string | null>(null);
  let addButton!: HTMLButtonElement;

  const currentList = () =>
    rows()
      .map((row) => normalize(row.text()))
      .filter((text) => text !== '');

  // The last list sent to the backend, or null after a failed save, so that the next commit retries.
  let submitted: string | null = JSON.stringify(untrack(currentList));

  /** Saves the list when it differs from the last one that was sent. */
  const submit = (onError: (err: unknown) => void) => {
    const list = currentList();
    const key = JSON.stringify(list);
    if (key === submitted) return;
    submitted = key;
    saveDailyHeadings(session, list).catch((err) => {
      submitted = null;
      onError(err);
    });
  };

  const commit = () => {
    setError(null);
    submit((err) => setError(mapTauriError(err, t)));
  };

  const add = () => setRows([...rows(), createRow('', true)]);

  const remove = (row: Row) => {
    setRows(rows().filter((other) => other !== row));
    commit();
    // The focused button is gone. Keep the keyboard position in this section.
    queueMicrotask(() => addButton?.focus());
  };

  const move = (index: number, offset: -1 | 1) => {
    const next = [...rows()];
    [next[index], next[index + offset]] = [next[index + offset], next[index]];
    setRows(next);
    commit();
  };

  /** The shortcut number of each row: rows without text are not stored, so they do not count. */
  const numbers = createMemo(() => {
    let count = 0;
    return new Map(rows().map((row) => [row, normalize(row.text()) ? ++count : 0]));
  });
  const shortcut = (row: Row) => {
    const number = numbers().get(row) ?? 0;
    return number > 0 && number <= DAILY_HEADING_SHORTCUTS ? `${getModKeyLabel()}+${number}` : '';
  };

  // Closing the dialog removes a focused field without a `change` event. After a lock or a
  // journal switch the session is different, and the text must not be saved.
  onCleanup(() => {
    if (editorSession() !== session) return;
    submit((err) => log.warn('Failed to save the daily headings on close:', err));
  });

  const iconButton =
    'p-0.5 text-tertiary hover:text-primary disabled:opacity-30 disabled:cursor-not-allowed';

  return (
    <>
      <Show when={rows().length > 0}>
        <div class="mb-3 border border-primary rounded-md divide-y divide-primary">
          <For each={rows()}>
            {(row, index) => (
              <div class="flex items-center gap-2 px-3 py-2">
                <div class="flex flex-col">
                  <button
                    type="button"
                    disabled={index() === 0}
                    onClick={() => move(index(), -1)}
                    class={iconButton}
                    aria-label={t('prefs.writing.dailyHeadingsMoveUp', { number: index() + 1 })}
                  >
                    <ChevronUp size={12} />
                  </button>
                  <button
                    type="button"
                    disabled={index() === rows().length - 1}
                    onClick={() => move(index(), 1)}
                    class={iconButton}
                    aria-label={t('prefs.writing.dailyHeadingsMoveDown', { number: index() + 1 })}
                  >
                    <ChevronDown size={12} />
                  </button>
                </div>
                <input
                  type="text"
                  data-testid="daily-headings-input"
                  ref={(el) => {
                    if (row.isNew) queueMicrotask(() => el.focus());
                  }}
                  value={row.text()}
                  maxlength={MAX_DAILY_HEADING_CHARS}
                  onInput={(e) => row.setText(e.currentTarget.value)}
                  onChange={commit}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && !e.isComposing) commit();
                  }}
                  aria-label={t('prefs.writing.dailyHeadingsItem', { number: index() + 1 })}
                  class="min-w-0 flex-1 px-2 py-1 text-sm border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500"
                />
                <span class="hidden w-12 shrink-0 text-xs text-tertiary sm:block">
                  {shortcut(row)}
                </span>
                <button
                  type="button"
                  onClick={() => remove(row)}
                  class={iconButton}
                  aria-label={t('prefs.writing.dailyHeadingsRemove', { number: index() + 1 })}
                >
                  <X size={14} />
                </button>
              </div>
            )}
          </For>
        </div>
      </Show>
      <button
        ref={addButton}
        type="button"
        data-testid="daily-headings-add"
        disabled={rows().length >= MAX_DAILY_HEADINGS}
        onClick={add}
        class="flex items-center gap-1 text-sm text-blue-500 hover:underline disabled:opacity-50 disabled:cursor-not-allowed"
      >
        <Plus size={14} />
        {t('prefs.writing.dailyHeadingsAdd')}
      </button>
      <Show when={error()}>
        <p class="mt-2 text-xs text-error" role="alert">
          {error()}
        </p>
      </Show>
    </>
  );
}

/** Preferences → Writing: the daily headings of the open journal. */
export default function PreferencesDailyHeadingsSection() {
  const t = useI18n();

  onSettled(() => {
    if (editorSession() && dailyHeadingsStatus() !== 'ready') void loadDailyHeadings();
  });

  return (
    // Keyed: a restore starts a new session, and the list must then start again from the state.
    <Show when={editorSession()} keyed>
      {(session) => (
        <div>
          <h3 class="text-sm font-medium text-secondary mb-1">
            {t('prefs.writing.dailyHeadingsLabel')}
          </h3>
          <p class="text-xs text-tertiary leading-relaxed mb-3">
            {t('prefs.writing.dailyHeadingsHint')}
          </p>
          {/* Until the stored list is known, an edit would replace headings that are not shown. */}
          <Show when={dailyHeadingsStatus() === 'ready'}>
            <HeadingList session={session} />
          </Show>
          <Show when={dailyHeadingsStatus() === 'failed'}>
            <p class="text-xs text-error" role="alert">
              {t('prefs.writing.dailyHeadingsLoadFailed')}
            </p>
          </Show>
        </div>
      )}
    </Show>
  );
}
