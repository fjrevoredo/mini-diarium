import { Portal } from '@solidjs/web';
import type { DiaryEntry } from '../../lib/tauri';
import { For, Show, createSignal, onSettled, createMemo } from 'solid-js';
import { Lock, Unlock } from '@lucide/solid';
import { useI18n } from '../../i18n';

interface EntryNavBarProps {
  host?: HTMLDivElement;
  entries?: DiaryEntry[];
  activeTitle?: string;
  activeText?: string;
  previews?: boolean;
  hideTitles?: boolean;
  busy?: boolean;
  date?: string;
  total: number;
  index: number;
  onPrev: () => void;
  onNext: () => void;
  onGoTo?: (index: number) => void;
  onAdd: () => void;
  addDisabled?: boolean;
  addTitle?: string;
  onDelete?: () => void;
  deleteDisabled?: boolean;
  deleteTitle?: string;
  onToggleLock?: () => void;
  locked?: boolean;
  lockDisabled?: boolean;
  lockTitle?: string;
}

// Parse into an inert template so embedded media never loads.
export function entryExcerpt(html: string) {
  const template = document.createElement('template');
  template.innerHTML = html;
  const fragment = template.content;
  fragment.querySelectorAll('script,style').forEach((node) => node.remove());
  fragment
    .querySelectorAll('p,li,h1,h2,h3,h4,h5,h6,br,div,blockquote,pre')
    .forEach((node) => node.after(' '));
  return (fragment.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 120);
}

export function EntryNavBar(props: EntryNavBarProps) {
  const t = useI18n();

  const [wide, setWide] = createSignal(false);
  onSettled(() => {
    if (!window.matchMedia) return;
    const media = window.matchMedia('(min-width: 1024px)');
    const update = () => setWide(media.matches);
    update();
    media.addEventListener('change', update);
    return () => media.removeEventListener('change', update);
  });
  const addButton = () => (
    <button
      type="button"
      data-testid="entry-add-button"
      onClick={() => props.onAdd()}
      disabled={props.addDisabled}
      title={props.addTitle}
      class="px-2 py-0.5 rounded hover:bg-hover text-tertiary disabled:opacity-30"
      aria-label={props.addTitle ?? t('editor.addEntry')}
    >
      +
    </button>
  );
  const prevButton = () => (
    <button
      type="button"
      data-testid="entry-prev-button"
      onClick={() => props.onPrev()}
      disabled={props.index === 0}
      class="px-2 py-0.5 rounded disabled:opacity-30 hover:bg-hover"
      aria-label={t('editor.prevEntry')}
    >
      ←
    </button>
  );
  const nextButton = () => (
    <button
      type="button"
      data-testid="entry-next-button"
      onClick={() => props.onNext()}
      disabled={props.index === props.total - 1}
      class="px-2 py-0.5 rounded disabled:opacity-30 hover:bg-hover"
      aria-label={t('editor.nextEntry')}
    >
      →
    </button>
  );
  const navigation = () => (
    <Show
      when={wide() && props.host}
      fallback={
        <>
          <div class="mr-auto min-w-0 overflow-x-auto">
            <Show when={props.total >= 2}>
              <div class="flex items-center gap-2">
                {prevButton()}
                <For each={[...Array(props.total).keys()]}>
                  {(i) => (
                    <button
                      type="button"
                      data-testid={`entry-number-button-${i + 1}`}
                      aria-current={i === props.index ? 'true' : undefined}
                      aria-label={t('editor.goToEntry', { number: i + 1 })}
                      onClick={() => props.onGoTo?.(i)}
                      class={`px-1.5 py-0.5 rounded hover:bg-hover ${i === props.index ? 'font-bold text-primary' : 'text-tertiary'}`}
                    >
                      {i + 1}
                    </button>
                  )}
                </For>
                {nextButton()}
              </div>
            </Show>
          </div>
          {addButton()}
        </>
      }
    >
      {(host) => (
        <Portal mount={host()}>
          <div class="border-t border-primary pt-4" inert={props.busy}>
            <div class="flex items-center gap-1 mb-2 text-sm">
              <strong class="mr-auto">{props.date}</strong>
              <Show when={props.total >= 2}>
                {prevButton()}
                {nextButton()}
              </Show>
              {addButton()}
            </div>
            <For each={props.entries ?? []}>
              {(entry, index) => {
                const active = () => index() === props.index;
                const title = () =>
                  props.hideTitles ? '' : (active() ? props.activeTitle : entry.title)?.trim();
                const excerpt = createMemo(() =>
                  props.previews
                    ? entryExcerpt((active() ? props.activeText : entry.text) ?? '')
                    : '',
                );
                return (
                  <button
                    type="button"
                    class="day-entry"
                    data-testid={`entry-number-button-${index() + 1}`}
                    aria-current={active() ? 'true' : undefined}
                    onClick={() => props.onGoTo?.(index())}
                  >
                    <span class="flex items-center gap-2">
                      <span class="truncate">
                        {title() || excerpt() || t('timeline.untitled') + ' ' + (index() + 1)}
                      </span>
                      <Show when={entry.locked}>
                        <Lock size={14} class="shrink-0" aria-hidden="true" />
                        <span class="sr-only">{t('timeline.lockedIndicator')}</span>
                      </Show>
                    </span>
                    <Show when={title() && excerpt()}>
                      <span class="block truncate text-xs text-secondary mt-1">{excerpt()}</span>
                    </Show>
                  </button>
                );
              }}
            </For>
          </div>
        </Portal>
      )}
    </Show>
  );
  return (
    <div data-testid="entry-nav-bar" class="flex items-center justify-between px-4 pt-2 text-sm">
      {navigation()}
      <div
        class="flex items-center gap-2"
        style={{ 'margin-inline-start': wide() && props.host ? 'auto' : undefined }}
      >
        <Show when={props.onToggleLock}>
          <button
            type="button"
            data-testid="entry-lock-button"
            onClick={() => props.onToggleLock!()}
            disabled={props.lockDisabled}
            title={props.lockTitle}
            aria-pressed={props.locked ? 'true' : 'false'}
            class="px-2 py-0.5 rounded hover:bg-hover text-tertiary disabled:opacity-30"
            aria-label={
              props.lockTitle ?? (props.locked ? t('editor.unlockEntry') : t('editor.lockEntry'))
            }
          >
            {props.locked ? <Lock size={16} /> : <Unlock size={16} />}
          </button>
        </Show>
        <Show when={props.total > 1 && props.onDelete}>
          <button
            type="button"
            data-testid="entry-delete-button"
            onClick={() => props.onDelete!()}
            disabled={props.deleteDisabled}
            title={props.deleteTitle}
            class="px-2 py-0.5 rounded hover:bg-hover text-tertiary disabled:opacity-30"
            aria-label={props.deleteTitle ?? t('editor.deleteEntry')}
          >
            −
          </button>
        </Show>
      </div>
    </div>
  );
}
