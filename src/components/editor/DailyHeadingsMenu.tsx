import { For, Show } from 'solid-js';
import { DropdownMenu } from '@kobalte/core/dropdown-menu';
import { Heading } from '@lucide/solid';
import type { Editor } from '@tiptap/core';
import { useI18n } from '../../i18n';
import {
  DAILY_HEADING_SHORTCUTS,
  insertAllDailyHeadings,
  insertDailyHeading,
} from '../../lib/daily-headings';
import { keepFocusOutside } from '../../lib/focus-guard';
import { getModKeyLabel } from '../../lib/mod-key';
import { dailyHeadings } from '../../state/templates';
import {
  isDailyHeadingsMenuOpen,
  setIsDailyHeadingsMenuOpen,
  setIsPreferencesOpen,
} from '../../state/ui';

interface DailyHeadingsMenuProps {
  editor: Editor | null;
  locked?: boolean;
  class: string;
}

const ITEM_CLASS =
  'flex w-full items-center gap-4 rounded px-3 py-2 text-left text-sm text-primary hover:bg-hover data-[highlighted]:bg-hover cursor-pointer outline-none';

/**
 * The menu selects on `keydown`, and the insert moves the focus to the editor at once. Without
 * this, the same key press then also types a line break or a space there.
 */
function keepKeyInMenu(e: KeyboardEvent): void {
  if (e.key === 'Enter' || e.key === ' ') e.preventDefault();
}

/** Toolbar menu that inserts one daily heading or all of them at the cursor. */
export default function DailyHeadingsMenu(props: DailyHeadingsMenuProps) {
  const t = useI18n();

  return (
    <DropdownMenu open={isDailyHeadingsMenuOpen()} onOpenChange={setIsDailyHeadingsMenuOpen}>
      <DropdownMenu.Trigger
        data-testid="daily-headings-button"
        class={props.class}
        title={t('editor.toolbar.dailyHeadings')}
        aria-label={t('editor.toolbar.dailyHeadings')}
        // The toolbar of a locked entry blocks only the pointer. This blocks the keyboard too.
        disabled={props.locked}
      >
        <Heading size={18} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          ref={keepFocusOutside}
          class="z-50 min-w-[12rem] max-w-[20rem] overflow-y-auto rounded-lg bg-primary p-1 data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95"
          style={{
            'box-shadow': 'var(--shadow-lg)',
            'max-height': 'min(24rem, var(--kb-popper-content-available-height, 24rem))',
          }}
        >
          <Show
            when={dailyHeadings().length > 0}
            fallback={
              <DropdownMenu.Item
                data-testid="daily-headings-set-up"
                class={ITEM_CLASS}
                onSelect={() => setIsPreferencesOpen(true)}
              >
                {t('editor.toolbar.dailyHeadingsSetUp')}
              </DropdownMenu.Item>
            }
          >
            <For each={dailyHeadings()}>
              {(heading, index) => (
                <DropdownMenu.Item
                  data-testid="daily-headings-item"
                  class={ITEM_CLASS}
                  onKeyDown={keepKeyInMenu}
                  onSelect={() => props.editor && insertDailyHeading(props.editor, heading)}
                >
                  <span class="min-w-0 flex-1 truncate" title={heading}>
                    {heading}
                  </span>
                  <Show when={index() < DAILY_HEADING_SHORTCUTS}>
                    <span class="shrink-0 text-xs text-tertiary">
                      {getModKeyLabel()}+{index() + 1}
                    </span>
                  </Show>
                </DropdownMenu.Item>
              )}
            </For>
            <DropdownMenu.Separator class="my-1 border-t border-primary" />
            <DropdownMenu.Item
              data-testid="daily-headings-insert-all"
              class={ITEM_CLASS}
              onKeyDown={keepKeyInMenu}
              onSelect={() => props.editor && insertAllDailyHeadings(props.editor, dailyHeadings())}
            >
              {t('editor.toolbar.dailyHeadingsInsertAll')}
            </DropdownMenu.Item>
          </Show>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu>
  );
}
