import { describe, it, expect, vi, beforeEach } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import {
  listPlugins,
  inspectPluginFile,
  installPlugin,
  removePlugin,
  reloadPlugins,
  revealPluginsFolder,
  listImportPlugins,
  listExportPlugins,
  runImportPlugin,
  runExportPlugin,
  type PluginInfo,
} from './plugins';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);

const PLUGIN: PluginInfo = {
  id: 'obsidian',
  name: 'Obsidian',
  file_extensions: ['md'],
  builtin: true,
};

const JOB = { jobId: 'job-1', session: '7' };

describe('plugins command wrappers (IPC contract)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(undefined);
  });

  it.each([
    ['list_plugins', () => listPlugins(), undefined],
    ['reload_plugins', () => reloadPlugins(), undefined],
    ['reveal_plugins_folder', () => revealPluginsFolder(), undefined],
    ['remove_plugin', () => removePlugin('rhai:mine'), { pluginId: 'rhai:mine' }],
    ['inspect_plugin_file', () => inspectPluginFile('/a.rhai'), { filePath: '/a.rhai' }],
    [
      'install_plugin',
      () => installPlugin('/a.rhai', 'abc', true),
      { filePath: '/a.rhai', fingerprint: 'abc', replace: true },
    ],
  ])('%s gets its arguments and passes the result through', async (command, call, args) => {
    const result = { plugins: [], failures: [] };
    mockInvoke.mockResolvedValue(result);
    await expect(call()).resolves.toEqual(result);
    expect(mockInvoke).toHaveBeenCalledExactlyOnceWith(...(args ? [command, args] : [command]));
  });

  it('listImportPlugins → list_import_plugins and passes plugins through', async () => {
    mockInvoke.mockResolvedValue([PLUGIN]);
    await expect(listImportPlugins()).resolves.toEqual([PLUGIN]);
    expect(mockInvoke).toHaveBeenCalledWith('list_import_plugins');
  });

  it('listExportPlugins → list_export_plugins and passes plugins through', async () => {
    mockInvoke.mockResolvedValue([PLUGIN]);
    await expect(listExportPlugins()).resolves.toEqual([PLUGIN]);
    expect(mockInvoke).toHaveBeenCalledWith('list_export_plugins');
  });

  it('runImportPlugin → run_import_plugin { pluginId, filePath } (camelCase)', async () => {
    const result = { entries_imported: 3, entries_skipped: 1 };
    mockInvoke.mockResolvedValue(result);
    await expect(runImportPlugin('obsidian', '/in.md', JOB)).resolves.toEqual(result);
    expect(mockInvoke).toHaveBeenCalledWith('run_import_plugin', {
      pluginId: 'obsidian',
      filePath: '/in.md',
      ...JOB,
    });
  });

  it('runExportPlugin → run_export_plugin { pluginId, filePath, ...options }', async () => {
    const result = { entries_exported: 4, file_path: '/out.md' };
    mockInvoke.mockResolvedValue(result);
    await expect(
      runExportPlugin('obsidian', '/out.md', JOB, { dateFrom: '2024-01-01' }),
    ).resolves.toEqual(result);
    expect(mockInvoke).toHaveBeenCalledWith('run_export_plugin', {
      pluginId: 'obsidian',
      filePath: '/out.md',
      ...JOB,
      dateFrom: '2024-01-01',
    });
  });

  it('runExportPlugin omits option keys when no options are given', async () => {
    mockInvoke.mockResolvedValue({ entries_exported: 0, file_path: '/out.md' });
    await runExportPlugin('obsidian', '/out.md', JOB);
    expect(mockInvoke).toHaveBeenCalledWith('run_export_plugin', {
      pluginId: 'obsidian',
      filePath: '/out.md',
      ...JOB,
    });
  });
});
