import { createEffect, createSignal, For, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import PluginSelect from '../plugins/PluginSelect';
import { visibleText } from '../../lib/untrusted-text';
import { open as openDialog } from '../../lib/dialog';
import { createLogger } from '../../lib/logger';
import {
  listImportPlugins,
  runImportPlugin,
  type PluginInfo,
  type ImportResult,
} from '../../lib/tauri';
import { useI18n } from '../../i18n';
import { isUnreadablePicture, mapTauriError } from '../../lib/errors';
import { createPluginListLoader } from '../../lib/createPluginListLoader';
import { editorSession } from '../../state/editorSession';
import {
  cancelJobByUser,
  clearInterruptedJob,
  isJobCancelled,
  jobState,
  runJob,
} from '../../state/jobs';
import JobProgress from './JobProgress';
import { preferences } from '../../state/preferences';
import { X, FileUp, CheckCircle, AlertCircle } from '@lucide/solid';

interface ImportOverlayProps {
  isOpen: boolean;
  onClose: () => void;
  onImportComplete?: () => void;
}

const log = createLogger('Import');

export default function ImportOverlay(props: ImportOverlayProps) {
  const t = useI18n();

  const [plugins, setPlugins] = createSignal<PluginInfo[]>([]);
  const [selectedPluginId, setSelectedPluginId] = createSignal<string>('');
  const [selectedFile, setSelectedFile] = createSignal<string | null>(null);
  const [importing, setImporting] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [result, setResult] = createSignal<ImportResult | null>(null);
  const [cancelled, setCancelled] = createSignal(false);
  // The last import stopped at a picture, so it can run again without such pictures.
  const [canSkipPictures, setCanSkipPictures] = createSignal(false);

  const clearOutcome = () => {
    setError(null);
    setResult(null);
    setCancelled(false);
    setCanSkipPictures(false);
  };

  createPluginListLoader(
    listImportPlugins,
    importing,
    (list) => {
      setPlugins(list);
      if (list.some((plugin) => plugin.id === selectedPluginId())) return;
      setSelectedPluginId(list[0]?.id ?? '');
      setSelectedFile(null);
    },
    (err) => log.error('Failed to load import plugins:', err),
  );

  const selectedPlugin = () => plugins().find((p) => p.id === selectedPluginId());

  // On open, because the dialog does not report every close: the parent can close it also.
  createEffect(
    () => props.isOpen,
    (isOpen) => {
      if (!isOpen) return;
      setSelectedFile(null);
      clearOutcome();
    },
  );

  const handleOpenChange = (open: boolean) => {
    if (!open && !importing()) handleClose();
  };

  const handleClose = () => {
    // The user has read here that the import stopped, so the unlock screen does not repeat it.
    clearInterruptedJob();
    props.onClose();
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && !importing()) {
      handleClose();
    }
  };

  const handleSelectFile = async () => {
    try {
      const plugin = selectedPlugin();
      const extensions = plugin?.file_extensions ?? ['json'];
      const selected = await openDialog({
        multiple: false,
        filters: [
          {
            name: visibleText(plugin?.name ?? 'File'),
            extensions,
          },
        ],
      });

      if (selected && typeof selected === 'string') {
        setSelectedFile(selected);
        clearOutcome();
      }
    } catch (err) {
      setError(mapTauriError(err, t));
    }
  };

  const handleImport = async (skipPictures: boolean) => {
    const file = selectedFile();
    const pluginId = selectedPluginId();
    if (!file) {
      setError(t('import.selectFilePlease'));
      return;
    }
    if (!pluginId) {
      setError(t('import.selectFormatPlease'));
      return;
    }

    setImporting(true);
    clearOutcome();
    const session = editorSession();

    try {
      const importResult = await runJob('import', (job) =>
        runImportPlugin(pluginId, file, job, skipPictures ? t('jobs.pictureNote') : undefined),
      );
      if (session !== editorSession()) return;
      setResult(importResult);
      if (importResult.entries_imported > 0) props.onImportComplete?.();
    } catch (err) {
      if (session !== editorSession()) return;
      if (isJobCancelled(err)) {
        setCancelled(true);
        return;
      }
      // Without the error: a script can put journal text into its message, and this log goes
      // into the debug dump.
      log.error('Import failed, plugin:', pluginId);
      setError(mapTauriError(err, t) || t('import.importFailed'));
      setCanSkipPictures(isUnreadablePicture(err));
    } finally {
      setImporting(false);
    }
  };

  const getFileName = (path: string | null): string => {
    if (!path) return '';
    const parts = path.replace(/\\/g, '/').split('/');
    return parts[parts.length - 1];
  };

  const formatCount = (num: number): string => {
    return num.toLocaleString(preferences().language);
  };

  return (
    <Dialog open={props.isOpen} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid="import-overlay"
            class="w-full max-w-md rounded-lg bg-primary p-6 data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={handleKeyDown}
          >
            <div class="flex items-center justify-between mb-4">
              <Dialog.Title class="text-lg font-semibold text-primary">
                {t('import.title')}
              </Dialog.Title>
              <Dialog.CloseButton
                class="rounded-md p-1 hover:bg-hover transition-colors"
                aria-label={t('import.closeAria')}
                disabled={importing()}
              >
                <X size={20} class="text-tertiary" />
              </Dialog.CloseButton>
            </div>

            <Dialog.Description class="text-sm text-secondary mb-6">
              {t('import.description')}
            </Dialog.Description>

            {/* Format Selection */}
            <div class="mb-4">
              <label for="format" class="block text-sm font-medium text-secondary mb-2">
                {t('import.formatLabel')}
              </label>
              <PluginSelect
                id="format"
                plugins={plugins()}
                value={selectedPluginId()}
                disabled={importing()}
                onChange={(id) => {
                  setSelectedPluginId(id);
                  setSelectedFile(null);
                  clearOutcome();
                }}
              />
            </div>

            {/* File Selection */}
            <div class="mb-6">
              <label class="block text-sm font-medium text-secondary mb-2">
                {t('import.fileLabel')}
              </label>
              <div class="flex gap-2">
                <div class="flex-1 px-3 py-2 border border-primary rounded-md bg-tertiary text-sm text-secondary truncate">
                  {selectedFile() ? getFileName(selectedFile()) : t('import.noFileSelected')}
                </div>
                <button
                  onClick={handleSelectFile}
                  disabled={importing()}
                  class="px-4 py-2 bg-tertiary text-secondary rounded-md hover:bg-hover transition-colors text-sm font-medium disabled:opacity-50 disabled:cursor-not-allowed"
                >
                  {t('common.browse')}
                </button>
              </div>
            </div>

            {/* Error Display */}
            <Show when={error()}>
              <div
                role="alert"
                class="mb-4 bg-error border border-error rounded-md p-4 flex items-start gap-2"
              >
                <AlertCircle size={20} class="text-error flex-shrink-0 mt-0.5" />
                <div class="flex-1">
                  <p class="text-sm font-medium text-error">{t('import.failedTitle')}</p>
                  <p class="text-sm text-error mt-1">{error()}</p>
                  <Show when={canSkipPictures()}>
                    <button
                      data-testid="import-skip-pictures-button"
                      onClick={() => void handleImport(true)}
                      class="mt-3 px-3 py-2 bg-tertiary text-secondary rounded-md hover:bg-hover transition-colors text-sm font-medium"
                    >
                      {t('jobs.skipPictures')}
                    </button>
                  </Show>
                </div>
              </div>
            </Show>

            {/* Success Display */}
            <Show when={result() && !error()}>
              <div role="status" class="mb-4 bg-success border border-success rounded-md p-4">
                <div class="flex items-start gap-2 mb-3">
                  <CheckCircle size={20} class="text-success flex-shrink-0 mt-0.5" />
                  <p class="text-sm font-medium text-success">{t('import.successTitle')}</p>
                </div>
                <div class="space-y-2 text-sm text-success">
                  <div class="flex justify-between">
                    <span>{t('import.entriesImported')}</span>
                    <span class="font-semibold">{formatCount(result()!.entries_imported)}</span>
                  </div>
                  <Show when={result()!.entries_skipped > 0}>
                    <div class="flex justify-between">
                      <span>{t('import.entriesSkipped')}</span>
                      <span class="font-semibold">{formatCount(result()!.entries_skipped)}</span>
                    </div>
                  </Show>
                  <Show when={result()!.pictures_skipped.length > 0}>
                    <p>
                      {t('jobs.picturesSkipped', {
                        count: formatCount(result()!.pictures_skipped.length),
                      })}
                    </p>
                    <ul data-testid="import-skipped-pictures" class="max-h-40 overflow-y-auto">
                      <For each={result()!.pictures_skipped}>
                        {(item) => (
                          <li>
                            {t('jobs.pictureSkippedItem', {
                              entry: formatCount(item.entry),
                              date: item.date,
                              picture: item.picture,
                            })}
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                </div>
              </div>
            </Show>

            <Show when={cancelled()}>
              <p role="status" class="mb-4 rounded-md bg-tertiary p-4 text-sm text-secondary">
                {t('jobs.importCancelled')}
              </p>
            </Show>

            <Show when={importing()}>
              <JobProgress label={t('import.importing')} />
            </Show>
            <Show when={selectedFile() && !result()}>
              <p class="mb-4 text-xs text-tertiary">{t('jobs.importLockHint')}</p>
            </Show>

            {/* Action Buttons */}
            <div class="flex justify-end gap-3">
              <button
                data-testid="import-cancel-button"
                onClick={() => (importing() ? cancelJobByUser() : handleClose())}
                disabled={importing() && jobState() !== 'running'}
                class="px-4 py-2 text-sm font-medium text-secondary hover:bg-hover rounded-md transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              >
                {result() ? t('common.close') : t('common.cancel')}
              </button>
              <Show when={!result()}>
                <button
                  onClick={() => void handleImport(false)}
                  disabled={!selectedFile() || importing()}
                  class="px-4 py-2 interactive-primary rounded-md transition-colors text-sm font-medium disabled:opacity-50 disabled:cursor-not-allowed flex items-center gap-2"
                >
                  <FileUp size={16} />
                  {t('import.startImport')}
                </button>
              </Show>
            </div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
