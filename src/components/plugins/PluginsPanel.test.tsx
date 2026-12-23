import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createSignal, flush } from 'solid-js';
import { screen, waitFor, within } from '@solidjs/testing-library';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import * as tauri from '../../lib/tauri';
import * as dialog from '../../lib/dialog';
import { clearRecentUiLogs, getRecentUiLogs } from '../../lib/logger';
import { respondToConfirm, resetConfirmDialogState } from '../../state/confirm-dialog';
import { pluginsVersion } from '../../state/plugins';
import PluginsPanel from './PluginsPanel';
import PluginsOverlay from './PluginsOverlay';

const builtIn: tauri.PluginDetails = {
  id: 'builtin:json',
  name: 'Fenmark JSON',
  type: 'import',
  file_extensions: ['json'],
  builtin: true,
};
const mine: tauri.PluginDetails = {
  id: 'rhai:mine',
  name: 'Mine',
  type: 'export',
  version: '1.2',
  author: 'Ada',
  file_extensions: ['txt', 'md'],
  builtin: false,
};
const preview: tauri.PluginPreview = {
  plugin: mine,
  source: 'fn format_entries(e) { "a\u202eb" }',
  fingerprint: 'abc',
  replaces: null,
};
const overview = (
  plugins: tauri.PluginDetails[],
  failures: tauri.PluginFailure[] = [],
): tauri.PluginOverview => ({ plugins, failures });

const renderPanel = () => renderWithI18n(() => <PluginsPanel isVisible={() => true} />);
const click = (testId: string) => fireEvent.click(screen.getByTestId(testId));

async function openInstallDialog(value: Partial<tauri.PluginPreview> = {}) {
  vi.mocked(openDialog).mockResolvedValue('/downloads/mine.rhai');
  vi.spyOn(tauri, 'inspectPluginFile').mockResolvedValue({ ...preview, ...value });
  click('plugins-install');
  return await screen.findByTestId('plugin-install-dialog');
}

describe('PluginsPanel', () => {
  beforeEach(() => {
    clearRecentUiLogs();
    vi.spyOn(tauri, 'listPlugins').mockResolvedValue(overview([builtIn]));
    vi.spyOn(tauri, 'isFlatpakSandbox').mockResolvedValue(false);
    vi.spyOn(tauri, 'installPlugin').mockResolvedValue(overview([builtIn, mine]));
    vi.spyOn(tauri, 'removePlugin').mockResolvedValue(overview([builtIn]));
    vi.spyOn(tauri, 'reloadPlugins').mockResolvedValue(overview([builtIn]));
  });

  afterEach(() => {
    resetConfirmDialogState();
    vi.restoreAllMocks();
  });

  it('shows the details of installed plugins, and Remove only for these', async () => {
    vi.mocked(tauri.listPlugins).mockResolvedValue(overview([builtIn, mine]));
    renderPanel();

    const [installed, json] = await screen.findAllByTestId('plugins-item');
    for (const text of ['Mine', 'Export', '1.2', 'Ada', '.txt, .md', /every entry/]) {
      expect(within(installed).getByText(text)).toBeInTheDocument();
    }
    expect(within(json).getByText('Import')).toBeInTheDocument();
    expect(within(json).getByText('.json')).toBeInTheDocument();
    expect(screen.getAllByTestId('plugins-remove')).toHaveLength(1);
  });

  it('shows why a script is not loaded, also when the reason contains a slash', async () => {
    const reason = { code: 'does_not_compile', detail: "Unexpected '/' (line 2)" };
    vi.mocked(tauri.listPlugins).mockResolvedValue(
      overview([], [{ id: 'rhai:bad', file_name: 'bad.rhai', reason }]),
    );
    renderPanel();

    const row = await screen.findByTestId('plugins-failure');
    expect(row).toHaveTextContent('bad.rhai');
    expect(row).toHaveTextContent("The script has an error: Unexpected '/' (line 2)");
  });

  it('installs a file only after the user confirms', async () => {
    renderPanel();
    const dialog = await openInstallDialog();
    const version = pluginsVersion();

    expect(dialog).toHaveTextContent(/Not verified/);
    expect(screen.getByTestId('plugin-install-export-warning')).toBeInTheDocument();
    expect(tauri.installPlugin).not.toHaveBeenCalled();

    click('plugin-install-confirm');
    expect(await screen.findByTestId('plugins-notice')).toHaveTextContent('Installed: Mine');
    expect(tauri.installPlugin).toHaveBeenCalledWith('/downloads/mine.rhai', 'abc', false);
    expect(pluginsVersion()).toBe(version + 1);
    await waitFor(() => expect(tauri.listPlugins).toHaveBeenCalledTimes(2));
  });

  it('shows the script, with hidden characters made visible', async () => {
    renderPanel();
    await openInstallDialog();
    expect(screen.queryByTestId('plugin-install-script')).not.toBeInTheDocument();

    click('plugin-install-view-script');
    expect(screen.getByTestId('plugin-install-script')).toHaveTextContent('"a[U+202E]b"');
    click('plugin-install-view-script');
    expect(screen.queryByTestId('plugin-install-script')).not.toBeInTheDocument();
  });

  it('says when a detail is missing, and shows no export warning for an import plugin', async () => {
    renderPanel();
    const dialog = await openInstallDialog({
      plugin: { ...mine, type: 'import', version: undefined },
    });
    expect(dialog).toHaveTextContent('Not stated');
    expect(screen.queryByTestId('plugin-install-export-warning')).not.toBeInTheDocument();
  });

  it.each([
    [{ file_name: 'mine.rhai', plugin: { ...mine, version: '1.0' } }, 'Mine, version: 1.0'],
    [{ file_name: 'mine.rhai', plugin: null }, 'mine.rhai (not loaded)'],
  ])('asks to replace an installed plugin', async (replaces, text) => {
    renderPanel();
    await openInstallDialog({ replaces });
    expect(screen.getByRole('heading', { name: /Replace/ })).toBeInTheDocument();
    expect(screen.getByTestId('plugin-install-replaces')).toHaveTextContent(text);

    click('plugin-install-confirm');
    await waitFor(() =>
      expect(tauri.installPlugin).toHaveBeenCalledWith('/downloads/mine.rhai', 'abc', true),
    );
  });

  it('Escape closes the question only, and installs nothing', async () => {
    const onClose = vi.fn();
    renderWithI18n(() => <PluginsOverlay isOpen={true} onClose={onClose} />);
    const dialog = await openInstallDialog();

    fireEvent.keyDown(dialog, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByTestId('plugin-install-dialog')).toBeNull());
    expect(onClose).not.toHaveBeenCalled();
    expect(tauri.installPlugin).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(screen.getByTestId('plugins-install')).not.toHaveAttribute('aria-disabled'),
    );
  });

  it('shows a refusal, reads the plugins again, and does not log the message', async () => {
    vi.spyOn(tauri, 'inspectPluginFile').mockRejectedValue('The plugin has an error: secret/x');
    vi.mocked(openDialog).mockResolvedValue('/downloads/bad.rhai');
    renderPanel();
    click('plugins-install');
    expect(await screen.findByTestId('plugins-error')).toHaveTextContent('secret/x');

    vi.mocked(tauri.reloadPlugins).mockRejectedValue('The plugin could not be saved: denied');
    const version = pluginsVersion();
    click('plugins-reload');
    await waitFor(() => expect(screen.getByTestId('plugins-error')).toHaveTextContent(/be saved/));
    expect(pluginsVersion()).toBe(version + 1);
    expect(JSON.stringify(getRecentUiLogs())).not.toContain('secret');
  });

  it('does nothing when the file dialog is cancelled', async () => {
    const inspect = vi.spyOn(tauri, 'inspectPluginFile');
    vi.mocked(openDialog).mockImplementation(async () => {
      // The guard of the focus-loss lock is active while the dialog is open.
      expect(dialog.isDialogOpen()).toBe(true);
      return null;
    });
    renderPanel();
    click('plugins-install');
    await waitFor(() =>
      expect(screen.getByTestId('plugins-install')).not.toHaveAttribute('aria-disabled'),
    );
    expect(openDialog).toHaveBeenCalled();
    expect(inspect).not.toHaveBeenCalled();
  });

  it('removes a plugin on the unlock screen after the user confirms', async () => {
    vi.mocked(tauri.listPlugins).mockResolvedValue(overview([mine]));
    renderWithI18n(() => <PluginsOverlay isOpen={true} onClose={vi.fn()} />);
    await screen.findByTestId('plugins-item');

    click('plugins-remove');
    expect(await screen.findByTestId('confirm-dialog')).toHaveTextContent('Remove “Mine”?');
    click('confirm-dialog-cancel-button');
    await waitFor(() =>
      expect(screen.getByTestId('plugins-remove')).not.toHaveAttribute('aria-disabled'),
    );
    expect(tauri.removePlugin).not.toHaveBeenCalled();

    click('plugins-remove');
    await screen.findByTestId('confirm-dialog');
    click('confirm-dialog-confirm-button');
    expect(await screen.findByTestId('plugins-notice')).toHaveTextContent('Removed: Mine');
    expect(tauri.removePlugin).toHaveBeenCalledWith('rhai:mine');
  });

  it.each([
    ['copy.rhai', { code: 'duplicate_id', detail: 'mine.rhai' }],
    ['broken.rhai', { code: 'does_not_compile', detail: 'x' }],
  ])('names the other files that go too (%s)', async (file_name, reason) => {
    vi.mocked(tauri.listPlugins).mockResolvedValue(
      overview([builtIn, mine], [{ id: 'rhai:mine', file_name, reason }]),
    );
    renderWithI18n(() => <PluginsOverlay isOpen={true} onClose={vi.fn()} />);
    const row = await screen.findByTestId('plugins-failure');
    fireEvent.click(within(row).getByTestId('plugins-remove'));
    expect(await screen.findByTestId('confirm-dialog')).toHaveTextContent(
      /plugin ID, also: Mine\./,
    );
    respondToConfirm(false);
    await waitFor(() => expect(screen.queryByTestId('confirm-dialog')).toBeNull());

    fireEvent.click(within(screen.getAllByTestId('plugins-item')[0]).getByTestId('plugins-remove'));
    expect(await screen.findByTestId('confirm-dialog')).toHaveTextContent(`also: ${file_name}.`);
    respondToConfirm(false);
  });

  it('starts an action one time on a double click', async () => {
    renderPanel();
    await openInstallDialog();
    const confirm = screen.getByTestId('plugin-install-confirm');
    confirm.click();
    confirm.click();
    expect(await screen.findByTestId('plugins-notice')).toBeInTheDocument();
    expect(tauri.installPlugin).toHaveBeenCalledTimes(1);
  });

  it('starts no second action after the panel closed and opened again', async () => {
    const [visible, setVisible] = createSignal(true);
    let finish: (value: tauri.PluginOverview) => void = () => {};
    vi.mocked(tauri.reloadPlugins).mockReturnValue(new Promise((resolve) => (finish = resolve)));
    renderWithI18n(() => <PluginsPanel isVisible={visible} />);
    click('plugins-reload');
    setVisible(false);
    flush();
    setVisible(true);
    flush();
    click('plugins-reload');
    expect(tauri.reloadPlugins).toHaveBeenCalledTimes(1);

    finish(overview([builtIn]));
    await waitFor(() =>
      expect(screen.getByTestId('plugins-reload')).not.toHaveAttribute('aria-disabled'),
    );
    click('plugins-reload');
    expect(tauri.reloadPlugins).toHaveBeenCalledTimes(2);
  });

  it('gives the focus back to the button after Escape', async () => {
    renderPanel();
    screen.getByTestId('plugins-install').focus();
    const dialog = await openInstallDialog();
    await waitFor(() => expect(dialog).toContainElement(document.activeElement as HTMLElement));
    fireEvent.keyDown(dialog, { key: 'Escape' });
    await waitFor(() => expect(screen.getByTestId('plugins-install')).toHaveFocus());
  });

  it('reloads the plugins only when the user asks', async () => {
    renderPanel();
    await screen.findByTestId('plugins-item');
    expect(tauri.reloadPlugins).not.toHaveBeenCalled();
    click('plugins-reload');
    expect(await screen.findByTestId('plugins-notice')).toHaveTextContent('Plugins reloaded.');
  });

  it('opens the plugins folder without the focus-loss lock', async () => {
    const reveal = vi.spyOn(tauri, 'revealPluginsFolder').mockImplementation(async () => {
      expect(dialog.isDialogOpen()).toBe(true);
    });
    renderPanel();
    click('plugins-open-folder');
    await waitFor(() => expect(reveal).toHaveBeenCalled());
    expect(screen.queryByTestId('plugins-error')).not.toBeInTheDocument();
    expect(screen.queryByTestId('plugins-flatpak')).not.toBeInTheDocument();
  });

  it('opens the plugin catalog in the browser without the focus-loss lock', () => {
    const openUrl = vi.spyOn(dialog, 'openUrlSuppressingFocusLoss').mockReturnValue(undefined);
    renderPanel();
    click('plugins-find-more');
    expect(openUrl).toHaveBeenCalledExactlyOnceWith('https://fenmark.app/plugins/');
  });

  it('gives a hint on Flatpak', async () => {
    vi.mocked(tauri.isFlatpakSandbox).mockResolvedValue(true);
    renderPanel();
    expect(await screen.findByTestId('plugins-flatpak')).toBeInTheDocument();
  });

  it('shows an error when the list cannot be read', async () => {
    vi.mocked(tauri.listPlugins).mockRejectedValue('Registry failed');
    renderPanel();
    expect(await screen.findByTestId('plugins-error')).toHaveTextContent('Registry failed');
  });

  it('ignores a selected file after the panel closed', async () => {
    const [visible, setVisible] = createSignal(true);
    let choose: (path: string) => void = () => {};
    vi.mocked(openDialog).mockReturnValue(new Promise((resolve) => (choose = resolve)));
    const inspect = vi.spyOn(tauri, 'inspectPluginFile').mockResolvedValue(preview);
    renderWithI18n(() => <PluginsPanel isVisible={visible} />);
    click('plugins-install');

    setVisible(false);
    flush();
    choose('/downloads/mine.rhai');
    await Promise.resolve();
    setVisible(true);
    flush();

    await waitFor(() =>
      expect(screen.getByTestId('plugins-install')).not.toHaveAttribute('aria-disabled'),
    );
    expect(inspect).not.toHaveBeenCalled();
  });
});
