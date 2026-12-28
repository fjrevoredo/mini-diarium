import { describe, it, expect, vi, beforeEach } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { printEntries, type PrintLabels, type PrintResult } from './export';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);

describe('export command wrappers (IPC contract)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('printEntries → print_entries { labels, filter } and passes the result through', async () => {
    const labels: PrintLabels = {
      generated_label: 'Generated',
      tags_label: 'Tags',
      attachments_label: 'Attachments',
      no_entries_label: 'No entries',
      months: ['January'],
    };
    const printResult: PrintResult = { entries_exported: 2, html: '<html></html>' };
    mockInvoke.mockResolvedValue(printResult);
    await expect(printEntries(labels, { dateTo: '2024-03-01', tagIds: [2] })).resolves.toEqual(
      printResult,
    );
    expect(mockInvoke).toHaveBeenCalledWith('print_entries', {
      labels,
      filter: { dateTo: '2024-03-01', tagIds: [2] },
    });
  });
});
