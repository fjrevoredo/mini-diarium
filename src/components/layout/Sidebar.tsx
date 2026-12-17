import { Show, createEffect, onCleanup } from 'solid-js';
import { X, Calendar as CalendarIcon } from '@lucide/solid';
import Calendar from '../calendar/Calendar';
import { selectedDate, requestDateChange } from '../../state/ui';
import { getTodayString } from '../../lib/dates';
import { useI18n } from '../../i18n';
import { activeTagFilter, clearTagFilter } from '../../state/tags';
import Wordmark from '../brand/Wordmark';

interface SidebarProps {
  entryRef?: (el: HTMLDivElement) => void;
  isCollapsed: boolean;
  onClose?: () => void;
}

const FOCUSABLE_SELECTORS =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export default function Sidebar(props: SidebarProps) {
  const t = useI18n();

  // eslint-disable-next-line no-unassigned-vars -- SolidJS assigns via ref={sidebarRef}; ESLint can't see the JSX assignment
  let sidebarRef!: HTMLElement;
  let previousFocus: Element | null = null;

  createEffect(
    () => props.isCollapsed,
    (isCollapsed) => {
      if (!isCollapsed) {
        // Store element that had focus before sidebar opened
        previousFocus = document.activeElement;
        // Move focus into the sidebar after it renders
        requestAnimationFrame(() => {
          const firstFocusable = sidebarRef?.querySelector<HTMLElement>(FOCUSABLE_SELECTORS);
          firstFocusable?.focus();
        });
      } else {
        // Restore focus to the element that opened the sidebar
        if (previousFocus instanceof HTMLElement) {
          previousFocus.focus();
          previousFocus = null;
        }
      }
    },
  );

  const handleSidebarKeyDown = (e: KeyboardEvent) => {
    if (props.isCollapsed) return;
    if (e.key !== 'Tab') return;

    const focusable = Array.from(
      sidebarRef.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTORS),
    ).filter((el) => el.offsetParent !== null); // visible only

    if (focusable.length === 0) return;

    const first = focusable[0];
    const last = focusable[focusable.length - 1];

    if (e.shiftKey) {
      if (document.activeElement === first) {
        e.preventDefault();
        last.focus();
      }
    } else {
      if (document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  };

  onCleanup(() => {
    if (previousFocus instanceof HTMLElement) {
      previousFocus.focus();
      previousFocus = null;
    }
  });

  return (
    <>
      {/* Mobile overlay */}
      <Show when={!props.isCollapsed}>
        <div
          class="fixed inset-0 z-20 bg-black bg-opacity-50 lg:hidden"
          aria-hidden="true"
          onClick={() => props.onClose?.()}
        />
      </Show>

      {/* Sidebar */}
      <aside
        id="sidebar"
        style={{ width: '292px' }}
        ref={sidebarRef}
        onKeyDown={handleSidebarKeyDown}
        class={`fixed inset-y-0 left-0 z-30 shrink-0 transform bg-secondary border-r border-primary transition-transform duration-300 lg:relative lg:translate-x-0 ${
          props.isCollapsed ? '-translate-x-full' : 'translate-x-0'
        }`}
        aria-label={t('layout.sidebar.navigation')}
      >
        <div class="flex h-full flex-col">
          {/* Sidebar Header */}
          <div class="flex h-16 items-center justify-between border-b border-primary px-4">
            <h2 class="flex items-center gap-2 text-primary">
              {/* Brand lockup ratio (docs/brand/README.md): book 1.5x the wordmark cap height, gap half the book. */}
              <img src="/logo-transparent.svg" alt="" class="h-7 w-7" />
              <Wordmark class="h-4" />
            </h2>
            {/* Go to Today button */}
            <div class="ml-auto flex justify-start">
              <button
                onClick={() => void requestDateChange(getTodayString())}
                disabled={selectedDate() === getTodayString()}
                class="flex items-center gap-1 rounded-md bg-tertiary px-3 py-2 text-sm font-medium text-secondary hover:bg-active disabled:opacity-50 disabled:cursor-not-allowed"
                aria-label={t('layout.sidebar.goToToday')}
                title={t('layout.sidebar.goToToday')}
              >
                <CalendarIcon size={16} />
              </button>
            </div>

            <Show when={!props.isCollapsed}>
              <button
                onClick={() => props.onClose?.()}
                class="rounded p-2 hover:bg-hover text-primary lg:hidden"
                aria-label={t('layout.sidebar.closeMenu')}
              >
                <X size={24} />
              </button>
            </Show>
          </div>

          {/* Sidebar Content */}
          <div class="flex-1 overflow-y-auto p-4">
            <div class="space-y-4">
              {/* Tag filter banner */}
              <Show when={activeTagFilter()}>
                {(tag) => (
                  <div class="flex items-center gap-2 px-3 py-1.5 text-xs text-accent bg-tertiary border border-primary rounded-md">
                    <span class="flex-1 truncate">
                      {t('tags.filterActiveLabel')} {tag().name}
                    </span>
                    <button
                      type="button"
                      onClick={clearTagFilter}
                      class="flex-shrink-0 hover:opacity-75"
                      aria-label={t('tags.clearFilter')}
                    >
                      ×
                    </button>
                  </div>
                )}
              </Show>

              {/* Calendar */}
              <Calendar />
              <div ref={(el) => props.entryRef?.(el)} />
            </div>
          </div>
        </div>
      </aside>
    </>
  );
}
