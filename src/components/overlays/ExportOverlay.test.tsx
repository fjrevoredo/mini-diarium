import { describe, it, expect, beforeEach, vi, afterEach } from 'vitest';
import { createSignal, flush } from 'solid-js';
import { screen, waitFor, within } from '@solidjs/testing-library';
import { fireEvent } from '../../test/fire-event';
import { save as saveDialog } from '@tauri-apps/plugin-dialog';
import { renderWithI18n } from '../../test/i18n-test-utils';

import * as tauri from '../../lib/tauri';
import * as pdfLib from '../../lib/pdf';
import { clearRecentUiLogs, getRecentUiLogs } from '../../lib/logger';
import { registerCleanupCallback } from '../../state/entries';
import { interruptedJob, JOB_CANCELLED } from '../../state/jobs';
import { changePlugins } from '../../state/plugins';
import { resetTagsState } from '../../state/tags';
import ExportOverlay from './ExportOverlay';

const mockSession = vi.hoisted(() => ({ current: '7' as string | null }));

vi.mock('../../state/editorSession', async (original) => ({
  ...(await original<typeof import('../../state/editorSession')>()),
  captureEditorSession: () => mockSession.current ?? '7',
  editorSession: () => mockSession.current,
}));

const JOB = { jobId: expect.any(String), session: '7' };

const mockPlugins = [
  {
    id: 'builtin:markdown',
    name: 'Markdown',
    file_extensions: ['md'],
    builtin: true,
  },
];

const mockExportResult = {
  entries_exported: 5,
  file_path: '/home/user/mini-diarium-export.md',
};

const mockPrintResult = {
  entries_exported: 5,
  html: '<p>Test HTML</p>',
  job_token: 'tok-1',
};

function renderOverlay() {
  return renderWithI18n(() => <ExportOverlay isOpen={true} onClose={() => {}} />);
}

async function waitForPlugins() {
  await waitFor(() => {
    expect(screen.getByText('Markdown')).toBeInTheDocument();
  });
  // Switch to file export format so tests that test the export flow find "Start Export"
  const formatSelect = screen.getByLabelText('Format') as HTMLSelectElement;
  fireEvent.change(formatSelect, { target: { value: 'builtin:markdown' } });
}

async function clickExport() {
  const exportButton = screen.getByRole('button', { name: /Start Export/ });
  await fireEvent.click(exportButton);
}

function ToggleWrapper() {
  const [open, setOpen] = createSignal(true);
  return (
    <>
      <button data-testid="close-ctrl" onClick={() => setOpen(false)}>
        close
      </button>
      <button data-testid="open-ctrl" onClick={() => setOpen(true)}>
        open
      </button>
      <ExportOverlay isOpen={open()} onClose={() => setOpen(false)} />
    </>
  );
}

describe('ExportOverlay after a change of the plugins', () => {
  beforeEach(() => {
    vi.spyOn(tauri, 'getAllTags').mockResolvedValue([]);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('shows the new list, and goes back to print when the selected plugin is gone', async () => {
    const list = vi.spyOn(tauri, 'listExportPlugins').mockResolvedValue(mockPlugins);
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Format') as HTMLSelectElement;

    const added = { id: 'rhai:mine', name: 'Mi\u202Ene', file_extensions: ['txt'], builtin: false };
    list.mockResolvedValue([added, { ...mockPlugins[0] }]);
    await changePlugins(async () => ({ plugins: [], failures: [] }));
    await waitFor(() => expect(select.options.length).toBe(3));
    expect(select.value).toBe('builtin:markdown');
    expect(screen.getByText('Mi[U+202E]ne')).toBeInTheDocument();

    list.mockResolvedValue([added]);
    await changePlugins(async () => ({ plugins: [], failures: [] }));
    await waitFor(() => expect(select.options.length).toBe(2));
    expect(select.value).toBe('print');
  });

  it('keeps the list when a later load fails', async () => {
    const list = vi.spyOn(tauri, 'listExportPlugins').mockResolvedValue(mockPlugins);
    renderOverlay();
    await waitForPlugins();
    list.mockRejectedValue('failed');
    await changePlugins(async () => ({ plugins: [], failures: [] }));
    await waitFor(() => expect(list).toHaveBeenCalledTimes(2));
    expect(screen.getByText('Markdown')).toBeInTheDocument();
  });
});

describe('ExportOverlay', () => {
  beforeEach(() => {
    vi.spyOn(tauri, 'listExportPlugins').mockResolvedValue(mockPlugins);
    vi.spyOn(tauri, 'runExportPlugin').mockResolvedValue(mockExportResult);
    vi.spyOn(tauri, 'printEntries').mockResolvedValue(mockPrintResult);
    vi.spyOn(tauri, 'getAllTags').mockResolvedValue([]);
    vi.spyOn(tauri, 'writePdfFile').mockResolvedValue(undefined);
    vi.spyOn(pdfLib, 'generatePdfFromElement').mockResolvedValue([0x25, 0x50, 0x44, 0x46]);
    vi.mocked(saveDialog).mockResolvedValue('/test/export.md');
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('renders filter mode selector with all four options', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter') as HTMLSelectElement;
    expect(select).toBeInTheDocument();
    expect(select.options.length).toBe(4);
    expect(select.options[0].value).toBe('all');
    expect(select.options[1].value).toBe('range');
    expect(select.options[2].value).toBe('month');
    expect(select.options[3].value).toBe('dates');
  });

  it('defaults to all entries filter mode', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter') as HTMLSelectElement;
    expect(select.value).toBe('all');
  });

  it('passes no date options when filter is all entries', async () => {
    renderOverlay();
    await waitForPlugins();
    await clickExport();

    await waitFor(() => {
      expect(tauri.runExportPlugin).toHaveBeenCalledWith(
        'builtin:markdown',
        '/test/export.md',
        JOB,
        undefined,
      );
    });
  });

  it('shows date range inputs when filter mode is range', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'range' } });

    expect(screen.getByLabelText('From')).toBeInTheDocument();
    expect(screen.getByLabelText('To')).toBeInTheDocument();
  });

  it('disables export when only one date is filled in range mode', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'range' } });

    const fromInput = screen.getByLabelText('From') as HTMLInputElement;
    fireEvent.input(fromInput, { target: { value: '2026-01-01' } });

    const exportButton = screen.getByRole('button', { name: /Start Export/ });
    expect(exportButton).toBeDisabled();
  });

  it('passes date range options when both dates are filled', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'range' } });

    const fromInput = screen.getByLabelText('From') as HTMLInputElement;
    const toInput = screen.getByLabelText('To') as HTMLInputElement;
    fireEvent.input(fromInput, { target: { value: '2026-01-01' } });
    fireEvent.input(toInput, { target: { value: '2026-03-31' } });

    await clickExport();

    await waitFor(() => {
      expect(tauri.runExportPlugin).toHaveBeenCalledWith(
        'builtin:markdown',
        '/test/export.md',
        JOB,
        {
          dateFrom: '2026-01-01',
          dateTo: '2026-03-31',
        },
      );
    });
  });

  it('shows month input when filter mode is month', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'month' } });

    expect(screen.getByLabelText('Month')).toBeInTheDocument();
  });

  it('disables export when month is not selected', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'month' } });

    const exportButton = screen.getByRole('button', { name: /Start Export/ });
    expect(exportButton).toBeDisabled();
  });

  it('passes correct date range for single month March 2026', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'month' } });

    const monthInput = screen.getByLabelText('Month') as HTMLInputElement;
    fireEvent.input(monthInput, { target: { value: '2026-03' } });

    await clickExport();

    await waitFor(() => {
      expect(tauri.runExportPlugin).toHaveBeenCalledWith(
        'builtin:markdown',
        '/test/export.md',
        JOB,
        {
          dateFrom: '2026-03-01',
          dateTo: '2026-03-31',
        },
      );
    });
  });

  it('passes correct date range for single month February 2024 (leap year)', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'month' } });

    const monthInput = screen.getByLabelText('Month') as HTMLInputElement;
    fireEvent.input(monthInput, { target: { value: '2024-02' } });

    await clickExport();

    await waitFor(() => {
      expect(tauri.runExportPlugin).toHaveBeenCalledWith(
        'builtin:markdown',
        '/test/export.md',
        JOB,
        {
          dateFrom: '2024-02-01',
          dateTo: '2024-02-29',
        },
      );
    });
  });

  it('resets filter state when switching filter mode', async () => {
    renderOverlay();
    await waitForPlugins();

    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'range' } });

    const fromInput = screen.getByLabelText('From') as HTMLInputElement;
    fireEvent.input(fromInput, { target: { value: '2026-01-01' } });

    fireEvent.change(select, { target: { value: 'all' } });
    fireEvent.change(select, { target: { value: 'range' } });

    const fromInputAgain = screen.getByLabelText('From') as HTMLInputElement;
    expect(fromInputAgain.value).toBe('');
  });

  it('disables export when from date is after to date', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByLabelText('Filter');
    fireEvent.change(select, { target: { value: 'range' } });

    const fromInput = screen.getByLabelText('From') as HTMLInputElement;
    const toInput = screen.getByLabelText('To') as HTMLInputElement;
    fireEvent.input(fromInput, { target: { value: '2026-12-31' } });
    fireEvent.input(toInput, { target: { value: '2026-01-01' } });

    const exportButton = screen.getByRole('button', { name: /Start Export/ });
    expect(exportButton).toBeDisabled();
  });

  describe('specific dates', () => {
    async function openDates() {
      renderOverlay();
      await waitForPlugins();
      fireEvent.change(screen.getByLabelText('Filter'), { target: { value: 'dates' } });
    }
    const type = (value: string) =>
      fireEvent.input(screen.getByLabelText('Date'), { target: { value } });
    const add = () => fireEvent.click(screen.getByRole('button', { name: 'Add date' }));
    const listed = () =>
      [...screen.getByTestId('export-dates').querySelectorAll('li')].map((li) =>
        li.textContent?.trim(),
      );
    const exportedFilter = async () => {
      await clickExport();
      await waitFor(() => expect(tauri.runExportPlugin).toHaveBeenCalled());
      return vi.mocked(tauri.runExportPlugin).mock.calls[0][3];
    };

    it('needs a date before the export can start', async () => {
      await openDates();
      expect(screen.getByRole('button', { name: /Start Export/ })).toBeDisabled();
      expect(screen.getByRole('button', { name: 'Add date' })).toBeDisabled();
    });

    it('exports the listed dates, sorted and each one time', async () => {
      await openDates();
      for (const date of ['2026-03-09', '2026-01-05', '2026-03-09', '2026-02-01']) {
        type(date);
        add();
      }
      expect(listed()).toEqual(['Jan 5, 2026', 'Feb 1, 2026', 'Mar 9, 2026']);
      fireEvent.click(screen.getByRole('button', { name: 'Remove Feb 1, 2026' }));
      expect(await exportedFilter()).toEqual({ dates: ['2026-01-05', '2026-03-09'] });
    });

    it('adds the date with Enter', async () => {
      await openDates();
      type('2026-01-05');
      fireEvent.keyDown(screen.getByLabelText('Date'), { key: 'Enter' });
      expect(listed()).toEqual(['Jan 5, 2026']);
      expect(screen.getByLabelText('Date')).toHaveValue('');
    });

    it('also exports the date that is still in the field', async () => {
      await openDates();
      type('2026-03-09');
      add();
      type('2026-01-05');
      expect(screen.getByText(/also includes the date in the field/)).toBeInTheDocument();
      expect(await exportedFilter()).toEqual({ dates: ['2026-01-05', '2026-03-09'] });
    });

    // Some webviews show date and month fields as text fields.
    it.each(['2026-02-30', '2026-3-9', '20260-01-05'])('refuses the date %s', async (wrong) => {
      await openDates();
      type('2026-03-09');
      add();
      // A date input of the test DOM drops text that is not a date.
      screen.getByLabelText('Date').setAttribute('type', 'text');
      type(wrong);
      expect(screen.getByRole('button', { name: 'Add date' })).toBeDisabled();
      expect(screen.getByRole('button', { name: /Start Export/ })).toBeDisabled();
      fireEvent.keyDown(screen.getByLabelText('Date'), { key: 'Enter' });
      expect(listed()).toEqual(['Mar 9, 2026']);
    });

    it.each(['2', '2026-3', '2026-13'])('refuses the month %s', async (wrong) => {
      await openDates();
      fireEvent.change(screen.getByLabelText('Filter'), { target: { value: 'month' } });
      screen.getByLabelText('Month').setAttribute('type', 'text');
      fireEvent.input(screen.getByLabelText('Month'), { target: { value: wrong } });
      expect(screen.getByRole('button', { name: /Start Export/ })).toBeDisabled();
    });
  });

  describe('tags', () => {
    const tag = (id: number, name: string) => ({ id, name, created_at: '' });

    beforeEach(() => {
      vi.mocked(tauri.getAllTags).mockResolvedValue([tag(3, 'travel'), tag(8, 'work')]);
    });
    afterEach(() => resetTagsState());

    it('shows no tag list when the journal has no tags', async () => {
      vi.mocked(tauri.getAllTags).mockResolvedValue([]);
      renderOverlay();
      await waitForPlugins();
      expect(screen.queryByTestId('export-tags')).not.toBeInTheDocument();
    });

    it('exports with the selected tags only', async () => {
      renderOverlay();
      await waitForPlugins();
      fireEvent.click(await screen.findByLabelText('travel'));
      fireEvent.click(screen.getByLabelText('work'));
      fireEvent.click(screen.getByLabelText('travel'));
      await clickExport();
      await waitFor(() =>
        expect(tauri.runExportPlugin).toHaveBeenCalledWith(
          'builtin:markdown',
          '/test/export.md',
          JOB,
          { tagIds: [8] },
        ),
      );
    });

    it('sends tags and dates together to the PDF export', async () => {
      vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');
      renderOverlay();
      await waitForPlugins();
      fireEvent.change(screen.getByLabelText('Format'), { target: { value: 'print' } });
      fireEvent.click(await screen.findByLabelText('travel'));
      // A new date mode keeps the tags.
      fireEvent.change(screen.getByLabelText('Filter'), { target: { value: 'month' } });
      fireEvent.input(screen.getByLabelText('Month'), { target: { value: '2026-03' } });
      fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
      await waitFor(() => expect(tauri.printEntries).toHaveBeenCalled());
      expect(vi.mocked(tauri.printEntries).mock.calls[0][1]).toEqual({
        dateFrom: '2026-03-01',
        dateTo: '2026-03-31',
        tagIds: [3],
      });
    });

    it('forgets the selected tags when the dialog opens again', async () => {
      renderWithI18n(() => <ToggleWrapper />);
      await waitForPlugins();
      fireEvent.click(await screen.findByLabelText('travel'));
      expect(screen.getByLabelText('travel')).toBeChecked();
      fireEvent.click(screen.getByTestId('close-ctrl'));
      fireEvent.click(screen.getByTestId('open-ctrl'));
      await waitFor(() => expect(screen.getByLabelText('travel')).not.toBeChecked());
    });
  });

  it('moves the focus to the close button after a successful export', async () => {
    renderOverlay();
    await waitForPlugins();
    screen.getByRole('button', { name: /Start Export/ }).focus();
    await clickExport();
    await screen.findByText('Export Successful!');
    await waitFor(() => expect(screen.getByTestId('export-cancel-button')).toHaveFocus());
  });

  it('gives the focus back to the export button after an export that did not finish', async () => {
    let closeSaveDialog = (_path: string | null) => {};
    vi.mocked(saveDialog).mockReturnValue(
      new Promise((resolve) => {
        closeSaveDialog = resolve;
      }),
    );
    renderOverlay();
    await waitForPlugins();
    const start = screen.getByRole('button', { name: /Start Export/ });
    start.focus();
    await clickExport();
    await waitFor(() => expect(start).toBeDisabled());
    // A browser takes the focus from a disabled button. jsdom does not.
    start.blur();
    closeSaveDialog(null);
    await waitFor(() => expect(start).toHaveFocus());
  });

  it('keeps the result and the buttons outside the part that scrolls', async () => {
    renderOverlay();
    await waitForPlugins();
    await clickExport();
    const fields = screen.getByTestId('export-fields');
    expect(fields).toContainElement(screen.getByLabelText('Filter'));
    expect(fields).not.toContainElement(await screen.findByText('Export Successful!'));
    expect(fields).not.toContainElement(screen.getByTestId('export-cancel-button'));
  });

  it('keeps the focus in the date fields when a date is added or removed', async () => {
    renderOverlay();
    await waitForPlugins();
    fireEvent.change(screen.getByLabelText('Filter'), { target: { value: 'dates' } });
    const field = await waitFor(() => document.querySelector<HTMLInputElement>('#export-date')!);
    for (const value of ['2024-01-01', '2024-01-02', '2024-01-03']) {
      fireEvent.input(field, { target: { value } });
      const add = screen.getByTestId('export-add-date-button');
      await waitFor(() => expect(add).toBeEnabled());
      add.focus();
      fireEvent.click(add);
      await waitFor(() => expect(add).toBeDisabled());
      expect(field).toHaveFocus();
    }
    const chips = () => within(screen.getByTestId('export-dates')).getAllByRole('button');
    const [first, second, third] = chips();
    fireEvent.click(second);
    await waitFor(() => expect(chips()).toEqual([first, third]));
    expect(third).toHaveFocus();
    fireEvent.click(third);
    await waitFor(() => expect(chips()).toEqual([first]));
    expect(first).toHaveFocus();
    fireEvent.click(first);
    await waitFor(() => expect(screen.queryByTestId('export-dates')).toBeNull());
    expect(field).toHaveFocus();
  });

  it('says that no entries match the filter', async () => {
    vi.mocked(tauri.runExportPlugin).mockRejectedValue('No entries match the filter');
    renderOverlay();
    await waitForPlugins();
    await clickExport();
    expect(
      await screen.findByText('No entries match the filter. No file was saved.'),
    ).toBeInTheDocument();
    // The message belongs to the old filter.
    fireEvent.change(screen.getByLabelText('Filter'), { target: { value: 'month' } });
    await waitFor(() => expect(screen.queryByText(/No file was saved/)).not.toBeInTheDocument());
  });

  it('generates PDF and writes to the file chosen by save dialog', async () => {
    vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');
    renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
    await waitFor(() => {
      expect(tauri.printEntries).toHaveBeenCalled();
      expect(pdfLib.generatePdfFromElement).toHaveBeenCalled();
      expect(tauri.writePdfFile).toHaveBeenCalledWith(
        '/test/export.pdf',
        expect.any(Array),
        '7',
        'tok-1',
      );
    });
  });

  it('shows success panel after PDF is saved', async () => {
    vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');
    renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
    await waitFor(() => expect(screen.getByRole('status')).toBeInTheDocument());
  });

  it('does not generate PDF when save dialog is cancelled', async () => {
    vi.mocked(saveDialog).mockResolvedValueOnce(null);
    renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
    await waitFor(() => expect(screen.getByRole('button', { name: /^Print$/ })).not.toBeDisabled());
    expect(pdfLib.generatePdfFromElement).not.toHaveBeenCalled();
    expect(tauri.writePdfFile).not.toHaveBeenCalled();
  });

  it('shows error when printEntries rejects', async () => {
    vi.spyOn(tauri, 'printEntries').mockRejectedValueOnce(new Error('network error'));
    renderOverlay();

    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));

    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
  });

  it('hides the print layer from users during PDF generation', async () => {
    let layerVisibility: string | null = null;
    vi.mocked(pdfLib.generatePdfFromElement).mockImplementationOnce(async (el) => {
      layerVisibility = (el as HTMLElement).style.visibility;
      return [0x25, 0x50, 0x44, 0x46];
    });

    vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');
    renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );

    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));

    await waitFor(() => {
      expect(pdfLib.generatePdfFromElement).toHaveBeenCalled();
      expect(layerVisibility).toBe('hidden');
    });
  });

  describe('print: img.decode() timing', () => {
    let decodeMock: ReturnType<typeof vi.fn>;

    beforeEach(() => {
      decodeMock = vi.fn();
      // jsdom does not implement HTMLImageElement.prototype.decode; vi.spyOn
      // requires the property to pre-exist, so assign it directly.
      (HTMLImageElement.prototype as unknown as { decode: typeof decodeMock }).decode = decodeMock;
    });

    afterEach(() => {
      delete (HTMLImageElement.prototype as { decode?: unknown }).decode;
    });

    it('does not generate the PDF until every image has finished decoding', async () => {
      const resolveDecodes: Array<() => void> = [];
      decodeMock.mockImplementation(
        () =>
          new Promise<void>((resolve) => {
            resolveDecodes.push(resolve);
          }),
      );

      vi.spyOn(tauri, 'printEntries').mockResolvedValueOnce({
        entries_exported: 1,
        html: '<img src="data:image/png;base64,AAAA" /><img src="data:image/png;base64,BBBB" />',
        job_token: 'tok-img-1',
      });
      vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');

      renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
      await waitFor(() =>
        expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
      );
      fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));

      await waitFor(() => expect(decodeMock).toHaveBeenCalledTimes(2));
      expect(pdfLib.generatePdfFromElement).not.toHaveBeenCalled();

      resolveDecodes.forEach((resolve) => resolve());
      await waitFor(() => expect(pdfLib.generatePdfFromElement).toHaveBeenCalled());
    });

    it('puts no active markup or remote image of an older entry into the page', async () => {
      vi.spyOn(tauri, 'printEntries').mockResolvedValueOnce({
        entries_exported: 1,
        html:
          '<div class="md-print-entry"><style>* { display: none }</style>' +
          '<p onclick="x()">Text<img src="https://e.example/a.png"></p></div>',
        job_token: 'tok-img-2',
      });
      vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');

      renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
      await waitFor(() =>
        expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
      );
      fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));

      await waitFor(() => expect(pdfLib.generatePdfFromElement).toHaveBeenCalled());
      const layer = vi.mocked(pdfLib.generatePdfFromElement).mock.lastCall![0];
      expect(layer.innerHTML).toBe('<div class="md-print-entry"><p>Text</p></div>');
    });

    it('still generates the PDF when decode() rejects for a broken image', async () => {
      decodeMock.mockRejectedValue(new Error('decode failed'));

      vi.spyOn(tauri, 'printEntries').mockResolvedValueOnce({
        entries_exported: 1,
        html: '<img src="data:image/png;base64,AAAA" />',
        job_token: 'tok-img-3',
      });
      vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');

      renderWithI18n(() => <ExportOverlay isOpen={true} onClose={vi.fn()} />);
      await waitFor(() =>
        expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
      );
      fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));

      await waitFor(() => expect(pdfLib.generatePdfFromElement).toHaveBeenCalled());
    });
  });

  it('does not call runExportPlugin when save dialog is cancelled', async () => {
    vi.mocked(saveDialog).mockResolvedValueOnce(null);
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: /Start Export/ }));

    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Start Export/ })).not.toBeDisabled(),
    );
    expect(tauri.runExportPlugin).not.toHaveBeenCalled();
  });

  it('shows error when export plugin fails', async () => {
    vi.spyOn(tauri, 'runExportPlugin').mockRejectedValueOnce(new Error('SECRET entry text'));
    clearRecentUiLogs();
    renderOverlay();
    await waitForPlugins();
    await clickExport();

    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    // The UI log goes into the debug dump, so it names the plugin only.
    const logged = JSON.stringify(getRecentUiLogs());
    expect(logged).toContain('Export failed, plugin:');
    expect(logged).not.toContain('SECRET');
  });

  it('shows Print / PDF as first format option and defaults to it', async () => {
    renderOverlay();
    await waitFor(() => {
      expect(screen.getByText('Print / PDF')).toBeInTheDocument();
    });
    const formatSelect = screen.getByLabelText('Format') as HTMLSelectElement;
    expect(formatSelect.options[0].value).toBe('print');
    expect(formatSelect.options[0].text).toBe('Print / PDF');
  });

  it('shows Print button when print format is selected', async () => {
    renderOverlay();
    await waitFor(() => {
      expect(screen.getByText('Print / PDF')).toBeInTheDocument();
    });
    const printButton = screen.getByRole('button', { name: /^Print$/ });
    expect(printButton).toBeInTheDocument();
  });

  it('clears error state when the overlay is reopened', async () => {
    vi.spyOn(tauri, 'printEntries').mockRejectedValueOnce(new Error('fail'));
    renderWithI18n(() => <ToggleWrapper />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());

    // Close and wait for portal to fully unmount before reopening.
    fireEvent.click(screen.getByTestId('close-ctrl'));
    await waitFor(() => expect(screen.queryByRole('alert')).not.toBeInTheDocument());

    fireEvent.click(screen.getByTestId('open-ctrl'));
    await waitFor(() => {
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument();
    });
  });

  it('clears success result when the overlay is reopened', async () => {
    vi.mocked(saveDialog).mockResolvedValueOnce('/test/export.pdf');
    renderWithI18n(() => <ToggleWrapper />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Print$/ }));
    // After a successful export the Print button is hidden by <Show when={!result()}>.
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: /^Print$/ })).not.toBeInTheDocument(),
    );

    // Close and reopen.
    fireEvent.click(screen.getByTestId('close-ctrl'));
    fireEvent.click(screen.getByTestId('open-ctrl'));

    // Print button reappearing proves createEffect cleared result() on reopen,
    // because Print is only rendered when result() is null.
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Print$/ })).toBeInTheDocument(),
    );
  });

  it('Cancel button calls onClose', async () => {
    const onClose = vi.fn();
    renderWithI18n(() => <ExportOverlay isOpen={true} onClose={onClose} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /^Cancel$/ })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole('button', { name: /^Cancel$/ }));
    expect(onClose).toHaveBeenCalled();
  });

  it('saves the open entry before the export reads the journal', async () => {
    const order: string[] = [];
    const unregister = registerCleanupCallback(async () => {
      await Promise.resolve();
      order.push('save');
    });
    vi.mocked(tauri.runExportPlugin).mockImplementationOnce(async () => {
      order.push('export');
      return mockExportResult;
    });
    renderOverlay();
    await waitForPlugins();
    await clickExport();
    await waitFor(() => expect(order).toEqual(['save', 'export']));
    unregister();
  });

  describe('while an export runs', () => {
    let finish!: (result: tauri.ExportResult) => void;
    let fail!: (reason: unknown) => void;

    async function startExport(onClose = vi.fn()) {
      vi.mocked(tauri.runExportPlugin).mockReturnValueOnce(
        new Promise((resolve, reject) => {
          finish = resolve;
          fail = reject;
        }),
      );
      vi.spyOn(tauri, 'cancelJob').mockResolvedValue(undefined);
      vi.spyOn(tauri, 'getJobProgress').mockResolvedValue({
        bytes_read: 0,
        bytes_total: 0,
        entries_done: 1234,
        entries_total: 4936,
      });
      renderWithI18n(() => <ExportOverlay isOpen={true} onClose={onClose} />);
      await waitForPlugins();
      await screen.findByText(/If the journal locks during the export/);
      await clickExport();
      await waitFor(() => expect(tauri.runExportPlugin).toHaveBeenCalled());
    }

    const clickCancel = async () => {
      fireEvent.click(screen.getByTestId('export-cancel-button'));
      const { jobId } = vi.mocked(tauri.runExportPlugin).mock.lastCall![2];
      expect(tauri.cancelJob).toHaveBeenCalledWith(jobId);
      await waitFor(() => expect(screen.getByTestId('export-cancel-button')).toBeDisabled());
      expect(screen.getByText('Stopping…')).toBeInTheDocument();
    };

    it('shows how many entries are written', async () => {
      await startExport();
      const bar = await screen.findByRole('progressbar');
      await waitFor(() => expect(bar).toHaveAttribute('aria-valuenow', '25'));
      expect(screen.getByText('Entries: 1,234 of 4,936')).toBeInTheDocument();
      finish(mockExportResult);
      await waitFor(() => expect(screen.queryByRole('progressbar')).not.toBeInTheDocument());
    });

    it('says after a cancel that no file was saved', async () => {
      await startExport();
      await clickCancel();
      fail(new Error(JOB_CANCELLED));
      await screen.findByText('The export was cancelled. No file was saved.');
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      expect(interruptedJob()).toBeNull();
      expect(screen.getByRole('button', { name: /Start Export/ })).toBeEnabled();
    });

    it('shows the result when the cancel was too late', async () => {
      await startExport();
      await clickCancel();
      finish(mockExportResult);
      await screen.findByText('Entries exported:');
      expect(screen.queryByText(/was cancelled/)).not.toBeInTheDocument();
    });

    it('forgets an interruption that the user has read here', async () => {
      const onClose = vi.fn();
      await startExport(onClose);
      fail(new Error(JOB_CANCELLED));
      await screen.findByText('The export was cancelled. No file was saved.');
      expect(interruptedJob()).toBe('export');
      fireEvent.click(screen.getByTestId('export-cancel-button'));
      flush();
      expect(onClose).toHaveBeenCalled();
      expect(interruptedJob()).toBeNull();
    });
  });
});
