import { createSignal } from 'solid-js';
import type { ExportFilter } from '../../lib/tauri';
import { addDays, addMonths } from '../../lib/dates';

export type DateMode = 'all' | 'range' | 'month' | 'dates';

/** Whether this is a real date, written as YYYY-MM-DD. A webview can show a date field as text. */
const isDate = (date: string) => addDays(date, 0) === date;

/** The filter fields of the export dialog and the filter that they make. */
export function createExportFilter() {
  const [mode, setModeSignal] = createSignal<DateMode>('all');
  const [dateFrom, setDateFrom] = createSignal('');
  const [dateTo, setDateTo] = createSignal('');
  const [month, setMonth] = createSignal('');
  const [listedDates, setListedDates] = createSignal<string[]>([]);
  const [newDate, setNewDate] = createSignal('');
  const [tagIds, setTagIds] = createSignal<number[]>([]);

  const setMode = (next: DateMode) => {
    setModeSignal(next);
    setDateFrom('');
    setDateTo('');
    setMonth('');
    setListedDates([]);
    setNewDate('');
  };

  const canAddDate = () => isDate(newDate());

  /** The listed dates and the date in the field, which the user can see but did not add yet. */
  const selectedDates = () => {
    const date = newDate();
    if (!canAddDate() || listedDates().includes(date)) return listedDates();
    return [...listedDates(), date].sort((a, b) => a.localeCompare(b));
  };

  /** The date condition, or null while a field is empty or wrong. */
  const dateFilter = (): ExportFilter | null => {
    switch (mode()) {
      case 'all':
        return {};
      case 'range': {
        const [from, to] = [dateFrom(), dateTo()];
        const valid = isDate(from) && isDate(to) && from <= to;
        return valid ? { dateFrom: from, dateTo: to } : null;
      }
      case 'month': {
        const from = `${month()}-01`;
        if (!isDate(from)) return null;
        return { dateFrom: from, dateTo: addDays(addMonths(from, 1), -1) };
      }
      case 'dates':
        if (newDate() && !canAddDate()) return null;
        return selectedDates().length > 0 ? { dates: selectedDates() } : null;
    }
  };

  /**
   * The filter for the backend, undefined to export all entries, or null while a field is empty
   * or wrong. Null must stop the export, because without the filter it would contain more.
   */
  const value = (): ExportFilter | undefined | null => {
    const dates = dateFilter();
    if (!dates) return null;
    const filter = { ...dates, ...(tagIds().length > 0 ? { tagIds: tagIds() } : {}) };
    return Object.keys(filter).length > 0 ? filter : undefined;
  };

  return {
    mode,
    setMode,
    dateFrom,
    setDateFrom,
    dateTo,
    setDateTo,
    month,
    setMonth,
    listedDates,
    newDate,
    setNewDate,
    canAddDate,
    addDate: () => {
      if (!canAddDate()) return;
      setListedDates(selectedDates());
      setNewDate('');
    },
    removeDate: (date: string) => setListedDates((dates) => dates.filter((d) => d !== date)),
    tagIds,
    toggleTag: (id: number) =>
      setTagIds((ids) => (ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id])),
    reset: () => {
      setMode('all');
      setTagIds([]);
    },
    value,
  };
}

export type ExportFilterFieldsState = ReturnType<typeof createExportFilter>;
