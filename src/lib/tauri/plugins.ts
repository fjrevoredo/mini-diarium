import { invoke } from '@tauri-apps/api/core';
import type { ImportResult, ExportResult, ExportFilter } from './export';
import type { JobRef } from './jobs';

// Plugin commands
/** Of a script, everything except `id` and `builtin` is an unverified claim of the file. */
export interface PluginInfo {
  id: string;
  name: string;
  file_extensions: string[];
  builtin: boolean;
  version?: string;
  author?: string;
  description?: string;
  homepage?: string;
  min_app_version?: string;
}

export interface PluginDetails extends PluginInfo {
  type: 'import' | 'export';
}

/** `code` is stable. `detail` can hold text of the script: show it, but never log it. */
export interface PluginFailureReason {
  code: string;
  detail?: string;
}

export interface PluginFailure {
  id: string;
  file_name: string;
  reason: PluginFailureReason;
}

export interface PluginOverview {
  plugins: PluginDetails[];
  /** The scripts in the plugins folder that are not loaded. */
  failures: PluginFailure[];
}

export interface PluginPreview {
  plugin: PluginDetails;
  source: string;
  /** Pass it to `installPlugin`, which refuses a file that changed after the preview. */
  fingerprint: string;
  /** The installed plugin with the same ID. Its `plugin` is null when it does not load. */
  replaces: { file_name: string; plugin: PluginDetails | null } | null;
}

export async function listPlugins(): Promise<PluginOverview> {
  return await invoke('list_plugins');
}

/** Checks a script file and tells what its installation would do. Changes nothing. */
export async function inspectPluginFile(filePath: string): Promise<PluginPreview> {
  return await invoke('inspect_plugin_file', { filePath });
}

export async function installPlugin(
  filePath: string,
  fingerprint: string,
  replace: boolean,
): Promise<PluginOverview> {
  return await invoke('install_plugin', { filePath, fingerprint, replace });
}

export async function removePlugin(pluginId: string): Promise<PluginOverview> {
  return await invoke('remove_plugin', { pluginId });
}

export async function reloadPlugins(): Promise<PluginOverview> {
  return await invoke('reload_plugins');
}

/** Opens the plugins folder in the file manager of the system. */
export async function revealPluginsFolder(): Promise<void> {
  return await invoke('reveal_plugins_folder');
}

export async function listImportPlugins(): Promise<PluginInfo[]> {
  return await invoke('list_import_plugins');
}

export async function listExportPlugins(): Promise<PluginInfo[]> {
  return await invoke('list_export_plugins');
}

/**
 * With `pictureNote`, the import leaves out pictures that it cannot read and puts this note at
 * their place. Without it, such a picture is an error.
 */
export async function runImportPlugin(
  pluginId: string,
  filePath: string,
  job: JobRef,
  pictureNote?: string,
): Promise<ImportResult> {
  return await invoke('run_import_plugin', { pluginId, filePath, ...job, pictureNote });
}

export async function runExportPlugin(
  pluginId: string,
  filePath: string,
  job: JobRef,
  filter?: ExportFilter,
): Promise<ExportResult> {
  return await invoke('run_export_plugin', {
    pluginId,
    filePath,
    ...job,
    ...(filter !== undefined ? { filter } : {}),
  });
}
