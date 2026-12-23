import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { screen, waitFor, fireEvent } from '@solidjs/testing-library';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { renderWithI18n } from '../../test/i18n-test-utils';
import * as tauri from '../../lib/tauri';
import { clearRecentUiLogs, getRecentUiLogs } from '../../lib/logger';
import { changePlugins } from '../../state/plugins';
import ImportOverlay from './ImportOverlay';
import { createSignal, flush } from 'solid-js';
import { interruptedJob, JOB_CANCELLED } from '../../state/jobs';

vi.mock('../../state/editorSession', async (original) => ({
  ...(await original<typeof import('../../state/editorSession')>()),
  captureEditorSession: () => '7',
}));

const mockPlugins: tauri.PluginInfo[] = [
  {
    id: 'builtin:json',
    name: 'Mini Diarium JSON',
    file_extensions: ['json'],
    builtin: true,
  },
];

const mockImportResult: tauri.ImportResult = {
  entries_imported: 5,
  entries_skipped: 2,
  pictures_skipped: [],
};

function renderOverlay(onClose = vi.fn(), onImportComplete = vi.fn()) {
  return renderWithI18n(() => (
    <ImportOverlay isOpen={true} onClose={onClose} onImportComplete={onImportComplete} />
  ));
}

async function waitForPlugins() {
  await waitFor(() => expect(screen.getByText('Mini Diarium JSON')).toBeInTheDocument());
}

describe('ImportOverlay', () => {
  beforeEach(() => {
    vi.spyOn(tauri, 'listImportPlugins').mockResolvedValue(mockPlugins);
    vi.spyOn(tauri, 'runImportPlugin').mockResolvedValue(mockImportResult);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('renders the dialog title when open', async () => {
    renderOverlay();
    await waitForPlugins();
    expect(screen.getByRole('heading', { name: 'Import Entries' })).toBeInTheDocument();
  });

  it('loads and populates the format select from listImportPlugins', async () => {
    renderOverlay();
    await waitForPlugins();
    const select = screen.getByRole('combobox') as HTMLSelectElement;
    expect(select.options.length).toBe(1);
    expect(select.options[0].text).toBe('Mini Diarium JSON');
  });

  describe('after a change of the plugins', () => {
    const added: tauri.PluginInfo = {
      id: 'rhai:mine',
      name: 'Mine',
      file_extensions: ['txt'],
      builtin: false,
    };
    const change = (list: tauri.PluginInfo[]) => {
      vi.mocked(tauri.listImportPlugins).mockResolvedValue(list);
      return changePlugins(async () => ({ plugins: [], failures: [] }));
    };
    const select = () => screen.getByRole('combobox') as HTMLSelectElement;

    it('shows the new list and keeps the selection and the file', async () => {
      vi.mocked(openDialog).mockResolvedValue('/some/export.json');
      renderOverlay();
      await waitForPlugins();
      fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
      await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());

      await change([added, { ...mockPlugins[0] }]);

      await waitFor(() => expect(select().options.length).toBe(2));
      expect(select().value).toBe('builtin:json');
      expect(screen.getByText('export.json')).toBeInTheDocument();
    });

    it('selects another format when the selected one is gone', async () => {
      vi.mocked(tauri.listImportPlugins).mockResolvedValue([added, ...mockPlugins]);
      renderOverlay();
      await waitForPlugins();
      expect(select().value).toBe('rhai:mine');

      await change(mockPlugins);

      await waitFor(() => expect(select().options.length).toBe(1));
      expect(select().value).toBe('builtin:json');
    });

    it('clears the file when the user selects another format', async () => {
      vi.mocked(tauri.listImportPlugins).mockResolvedValue([...mockPlugins, added]);
      vi.mocked(openDialog).mockResolvedValue('/some/export.json');
      renderOverlay();
      await waitForPlugins();
      fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
      await screen.findByText('export.json');

      fireEvent.change(select(), { target: { value: 'rhai:mine' } });
      await waitFor(() => expect(screen.queryByText('export.json')).not.toBeInTheDocument());
      expect(select().value).toBe('rhai:mine');
    });

    it('waits for the end of an import', async () => {
      let finish: (result: tauri.ImportResult) => void = () => {};
      vi.mocked(tauri.runImportPlugin).mockReturnValue(new Promise((r) => (finish = r)));
      vi.mocked(openDialog).mockResolvedValue('/some/export.json');
      renderOverlay();
      await waitForPlugins();
      fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
      await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
      fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
      await waitFor(() => expect(select()).toBeDisabled());

      await change([...mockPlugins, added]);
      await new Promise((r) => setTimeout(r, 20));
      expect(select().options.length).toBe(1);

      finish(mockImportResult);
      await waitFor(() => expect(select().options.length).toBe(2));
    });
  });

  it('shows "No file selected" text initially', async () => {
    renderOverlay();
    await waitForPlugins();
    expect(screen.getByText('No file selected')).toBeInTheDocument();
  });

  it('clicking Browse opens the file dialog', async () => {
    vi.mocked(openDialog).mockResolvedValue(null);
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(openDialog).toHaveBeenCalled());
  });

  it('shows the filename (not full path) after a file is selected', async () => {
    vi.mocked(openDialog).mockResolvedValue('/some/path/to/export.json');
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
  });

  it('import button is disabled when no file is selected', async () => {
    renderOverlay();
    await waitForPlugins();
    expect(screen.getByRole('button', { name: /Start Import/ })).toBeDisabled();
  });

  it.each([5, 0])('refreshes only when an import adds entries (added %i)', async (count) => {
    vi.mocked(tauri.runImportPlugin).mockResolvedValueOnce({
      ...mockImportResult,
      entries_imported: count,
    });
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    const onImportComplete = vi.fn();
    renderOverlay(vi.fn(), onImportComplete);
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await waitFor(() => expect(screen.getByRole('status')).toBeInTheDocument());
    expect(onImportComplete).toHaveBeenCalledTimes(count > 0 ? 1 : 0);
  });

  it('stays open while an import runs', async () => {
    let finish!: (result: tauri.ImportResult) => void;
    vi.mocked(tauri.runImportPlugin).mockReturnValueOnce(
      new Promise((resolve) => (finish = resolve)),
    );
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    const onClose = vi.fn();
    renderOverlay(onClose);
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await waitFor(() => expect(tauri.runImportPlugin).toHaveBeenCalled());
    fireEvent.keyDown(screen.getByTestId('import-overlay'), { key: 'Escape' });
    expect(onClose).not.toHaveBeenCalled();
    finish(mockImportResult);
    await waitFor(() => expect(screen.getByText('Entries imported:')).toBeInTheDocument());
    fireEvent.keyDown(screen.getByTestId('import-overlay'), { key: 'Escape' });
    expect(onClose).toHaveBeenCalled();
  });

  describe('while an import runs', () => {
    let finish!: (result: tauri.ImportResult) => void;
    let fail!: (reason: unknown) => void;

    async function startImport(onClose = vi.fn()) {
      vi.mocked(tauri.runImportPlugin).mockReturnValueOnce(
        new Promise((resolve, reject) => {
          finish = resolve;
          fail = reject;
        }),
      );
      vi.spyOn(tauri, 'cancelJob').mockResolvedValue(undefined);
      vi.spyOn(tauri, 'getJobProgress').mockResolvedValue({
        bytes_read: 5 * 1024 * 1024,
        bytes_total: 20 * 1024 * 1024,
        entries_done: 1234,
        entries_total: 0,
      });
      vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
      renderOverlay(vi.fn(onClose));
      await waitForPlugins();
      fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
      await screen.findByText('export.json');
      expect(screen.getByText(/If the journal locks during the import/)).toBeInTheDocument();
      fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
      await waitFor(() => expect(tauri.runImportPlugin).toHaveBeenCalled());
    }

    const clickCancel = async () => {
      fireEvent.click(screen.getByTestId('import-cancel-button'));
      const { jobId } = vi.mocked(tauri.runImportPlugin).mock.lastCall![2];
      expect(tauri.cancelJob).toHaveBeenCalledWith(jobId);
      await waitFor(() => expect(screen.getByTestId('import-cancel-button')).toBeDisabled());
      expect(screen.getByText('Stopping…')).toBeInTheDocument();
    };

    it('shows how much is read and stored', async () => {
      await startImport();
      const bar = screen.getByRole('progressbar');
      expect(bar).not.toHaveAttribute('aria-valuenow');
      await waitFor(() => expect(bar).toHaveAttribute('aria-valuenow', '25'));
      expect(screen.getByText('Entries: 1,234')).toBeInTheDocument();
      expect(screen.getByText('5.0 MB of 20.0 MB')).toBeInTheDocument();
      expect(screen.getByTestId('job-progress')).not.toHaveTextContent('export.json');
      finish(mockImportResult);
      await waitFor(() => expect(screen.queryByRole('progressbar')).not.toBeInTheDocument());
    });

    it('says after a cancel that nothing was imported', async () => {
      await startImport();
      await clickCancel();
      fail(new Error(JOB_CANCELLED));
      await screen.findByText('The import was cancelled. Nothing was imported.');
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      expect(interruptedJob()).toBeNull();
      // A second try is possible with the same file.
      expect(screen.getByRole('button', { name: /Start Import/ })).toBeEnabled();
    });

    it('shows the result when the cancel was too late', async () => {
      await startImport();
      await clickCancel();
      finish(mockImportResult);
      await screen.findByText('Entries imported:');
      expect(screen.queryByText(/was cancelled/)).not.toBeInTheDocument();
    });

    it('forgets an interruption that the user has read here', async () => {
      await startImport();
      fail(new Error(JOB_CANCELLED));
      await screen.findByText('The import was cancelled. Nothing was imported.');
      expect(interruptedJob()).toBe('import');
      fireEvent.click(screen.getByTestId('import-cancel-button'));
      flush();
      expect(interruptedJob()).toBeNull();
    });
  });

  it('can import again without the pictures that cannot be read', async () => {
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    vi.mocked(tauri.runImportPlugin)
      .mockRejectedValueOnce(
        'Picture 2 of entry 31 (2024-01-05) of the import cannot be read. Invalid data',
      )
      .mockResolvedValueOnce({
        ...mockImportResult,
        pictures_skipped: [
          { entry: 31, date: '2024-01-05', picture: 2 },
          { entry: 40, date: '2024-02-01', picture: 1 },
        ],
      });
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await screen.findByText('export.json');
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await screen.findByText(
      'Fenmark cannot read picture 2 of entry 31 (2024-01-05). Nothing was imported.',
    );
    expect(vi.mocked(tauri.runImportPlugin).mock.lastCall![3]).toBeUndefined();

    fireEvent.click(screen.getByTestId('import-skip-pictures-button'));
    const list = await screen.findByTestId('import-skipped-pictures');
    expect(vi.mocked(tauri.runImportPlugin).mock.lastCall![3]).toMatch(/^A picture was left out/);
    expect(screen.getByText('Pictures left out: 2')).toBeInTheDocument();
    expect([...list.children].map((item) => item.textContent)).toEqual([
      'Entry 31, 2024-01-05, picture 2',
      'Entry 40, 2024-02-01, picture 1',
    ]);
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('shows nothing of the last import when it opens again', async () => {
    vi.mocked(openDialog).mockResolvedValue('/some/export.json');
    const [open, setOpen] = createSignal(true);
    renderWithI18n(() => <ImportOverlay isOpen={open()} onClose={() => setOpen(false)} />);
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await screen.findByText('export.json');
    fireEvent.click(screen.getByRole('button', { name: 'Start Import' }));
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Start Import' })).not.toBeInTheDocument(),
    );
    fireEvent.click(screen.getByTestId('import-cancel-button'));
    await waitFor(() => expect(open()).toBe(false));

    setOpen(true);
    expect(await screen.findByRole('button', { name: 'Start Import' })).toBeDisabled();
    expect(screen.getByText('No file selected')).toBeInTheDocument();
  });

  it('offers no second try after another error', async () => {
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    vi.mocked(tauri.runImportPlugin).mockRejectedValueOnce('There is not enough free disk space');
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await screen.findByText('export.json');
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await screen.findByRole('alert');
    expect(screen.queryByTestId('import-skip-pictures-button')).not.toBeInTheDocument();
  });

  it('failed import shows an error alert', async () => {
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    vi.spyOn(tauri, 'runImportPlugin').mockRejectedValue(new Error('SECRET entry text'));
    clearRecentUiLogs();
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    // The UI log goes into the debug dump, so it names the plugin only.
    const logged = JSON.stringify(getRecentUiLogs());
    expect(logged).toContain('builtin:json');
    expect(logged).not.toContain('SECRET');
  });

  it('sanitizes raw Tauri error — does not display rusqlite internals to user', async () => {
    vi.mocked(openDialog).mockResolvedValue('/path/to/export.json');
    vi.spyOn(tauri, 'runImportPlugin').mockRejectedValue(
      new Error('rusqlite: disk I/O error at /home/user/diary.db'),
    );
    renderOverlay();
    await waitForPlugins();
    fireEvent.click(screen.getByRole('button', { name: 'Browse' }));
    await waitFor(() => expect(screen.getByText('export.json')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Start Import/ }));
    await waitFor(() => {
      expect(screen.queryByText(/rusqlite/i)).not.toBeInTheDocument();
      expect(screen.queryByText(/home\/user\/diary\.db/)).not.toBeInTheDocument();
      expect(screen.getByText('An internal error occurred.')).toBeInTheDocument();
    });
  });
});
