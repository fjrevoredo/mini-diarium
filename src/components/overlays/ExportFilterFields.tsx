import { For, Show } from 'solid-js';
import { X } from '@lucide/solid';
import { useI18n } from '../../i18n';
import { formatDateWithStyle } from '../../lib/dates';
import { preferences } from '../../state/preferences';
import { allTags } from '../../state/tags';
import type { DateMode, ExportFilterFieldsState } from './createExportFilter';

interface ExportFilterFieldsProps {
  filter: ExportFilterFieldsState;
  disabled: boolean;
}

const INPUT_CLASS =
  'w-full px-3 py-2 border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent disabled:bg-tertiary disabled:cursor-not-allowed';

export default function ExportFilterFields(props: ExportFilterFieldsProps) {
  const t = useI18n();
  const showDate = (date: string) => formatDateWithStyle(date, 'medium', preferences().language);

  // These buttons disable or remove themselves, so the focus must first move to another control.
  let dateField: HTMLInputElement | undefined;
  const addDate = () => {
    dateField?.focus();
    props.filter.addDate();
  };
  const removeDate = (date: string, button: HTMLElement) => {
    const chip = button.closest('li');
    const neighbor = chip?.nextElementSibling ?? chip?.previousElementSibling;
    (neighbor?.querySelector('button') ?? dateField)?.focus();
    props.filter.removeDate(date);
  };

  const input = (field: {
    id: string;
    type: 'date' | 'month';
    label: string;
    value: () => string;
    onInput: (value: string) => void;
    onEnter?: () => void;
    ref?: (el: HTMLInputElement) => void;
  }) => (
    <div class="flex-1">
      <label for={field.id} class="mb-1 block text-sm font-medium text-secondary">
        {field.label}
      </label>
      <input
        ref={(el) => field.ref?.(el)}
        id={field.id}
        type={field.type}
        value={field.value()}
        onInput={(e) => field.onInput(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') field.onEnter?.();
        }}
        disabled={props.disabled}
        class={INPUT_CLASS}
      />
    </div>
  );

  return (
    <>
      <div>
        <label for="export-filter" class="mb-2 block text-sm font-medium text-secondary">
          {t('export.filterModeLabel')}
        </label>
        <select
          id="export-filter"
          value={props.filter.mode()}
          onChange={(e) => props.filter.setMode(e.currentTarget.value as DateMode)}
          disabled={props.disabled}
          class="w-full border rounded-md px-3 py-2 text-sm bg-primary text-primary border-primary disabled:cursor-not-allowed focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:bg-tertiary"
        >
          <option value="all">{t('export.filterAll')}</option>
          <option value="range">{t('export.filterDateRange')}</option>
          <option value="month">{t('export.filterMonth')}</option>
          <option value="dates">{t('export.filterDates')}</option>
        </select>

        <Show when={props.filter.mode() === 'range'}>
          <div class="mt-3 flex gap-3">
            {input({
              id: 'export-date-from',
              type: 'date',
              label: t('export.dateFromLabel'),
              value: props.filter.dateFrom,
              onInput: props.filter.setDateFrom,
            })}
            {input({
              id: 'export-date-to',
              type: 'date',
              label: t('export.dateToLabel'),
              value: props.filter.dateTo,
              onInput: props.filter.setDateTo,
            })}
          </div>
        </Show>

        <Show when={props.filter.mode() === 'month'}>
          <div class="mt-3 flex">
            {input({
              id: 'export-month',
              type: 'month',
              label: t('export.monthLabel'),
              value: props.filter.month,
              onInput: props.filter.setMonth,
            })}
          </div>
        </Show>

        <Show when={props.filter.mode() === 'dates'}>
          <div class="mt-3 flex items-end gap-3">
            {input({
              id: 'export-date',
              type: 'date',
              label: t('export.dateLabel'),
              value: props.filter.newDate,
              onInput: props.filter.setNewDate,
              onEnter: props.filter.addDate,
              ref: (el) => (dateField = el),
            })}
            <button
              type="button"
              data-testid="export-add-date-button"
              onClick={addDate}
              disabled={props.disabled || !props.filter.canAddDate()}
              class="border rounded-md px-3 py-2 text-sm font-medium transition-colors text-secondary border-primary disabled:cursor-not-allowed disabled:opacity-50 hover:bg-hover"
            >
              {t('export.addDate')}
            </button>
          </div>
          <Show when={props.filter.listedDates().length > 0 && props.filter.canAddDate()}>
            <p role="status" class="mt-1 text-xs text-tertiary">
              {t('export.dateHint')}
            </p>
          </Show>
          <Show when={props.filter.listedDates().length > 0}>
            <ul
              data-testid="export-dates"
              aria-label={t('export.filterDates')}
              class="mt-3 flex flex-wrap gap-2"
            >
              <For each={props.filter.listedDates()}>
                {(date) => (
                  <li class="inline-flex items-center gap-1 border rounded-full py-0.5 pl-3 pr-1 text-sm bg-tertiary text-secondary border-primary">
                    {showDate(date)}
                    <button
                      type="button"
                      onClick={(e) => removeDate(date, e.currentTarget)}
                      disabled={props.disabled}
                      aria-label={t('export.removeDateAria', { date: showDate(date) })}
                      class="rounded-full p-1 disabled:cursor-not-allowed hover:bg-hover"
                    >
                      <X size={14} aria-hidden="true" />
                    </button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </Show>
      </div>

      <Show when={allTags().length > 0}>
        <fieldset
          class="mt-4 min-w-0"
          data-testid="export-tags"
          aria-describedby="export-tags-hint"
          disabled={props.disabled}
        >
          <legend class="mb-2 block text-sm font-medium text-secondary">
            {t('export.tagsLabel')}
          </legend>
          {/* The negative margin keeps the overlay scrollbar of WebKitGTK off the tag names. */}
          <ul class="max-h-32 overflow-y-auto pr-8 -mr-6">
            <For each={allTags()}>
              {(tag) => (
                <li>
                  <label class="flex items-start gap-2 px-1 py-1 text-sm text-primary">
                    <input
                      type="checkbox"
                      checked={props.filter.tagIds().includes(tag.id)}
                      onChange={() => props.filter.toggleTag(tag.id)}
                      class="mt-0.5"
                    />
                    <span class="min-w-0 break-words">{tag.name}</span>
                  </label>
                </li>
              )}
            </For>
          </ul>
          <p id="export-tags-hint" class="mt-1 text-xs text-tertiary">
            {t('export.tagsHint')}
          </p>
        </fieldset>
      </Show>
    </>
  );
}
