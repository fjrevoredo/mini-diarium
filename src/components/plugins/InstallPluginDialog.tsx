import { createSignal, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import type { PluginPreview } from '../../lib/tauri';
import { visibleText } from '../../lib/untrusted-text';
import { useI18n } from '../../i18n';
import PluginFacts, { formatExtensions, type PluginFact } from './PluginFacts';

interface InstallPluginDialogProps {
  /** The dialog is open while this is set. */
  preview: PluginPreview | null;
  onCancel: () => void;
  onInstall: () => void;
}

/** Shows what a script file says about itself, and asks before it is installed. */
export default function InstallPluginDialog(props: InstallPluginDialogProps) {
  return (
    <Dialog
      open={props.preview !== null}
      onOpenChange={(open) => {
        if (!open) props.onCancel();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid="plugin-install-dialog"
            class="max-h-full overflow-y-auto w-full max-w-xl bg-primary text-primary p-6 rounded-lg"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={(e: KeyboardEvent) => {
              // Escape closes this dialog only, not the one behind it.
              if (e.key === 'Escape') {
                e.stopPropagation();
                props.onCancel();
              }
            }}
          >
            <Show when={props.preview}>
              {(preview) => (
                <InstallQuestion
                  preview={preview()}
                  onCancel={props.onCancel}
                  onInstall={props.onInstall}
                />
              )}
            </Show>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}

function InstallQuestion(props: {
  preview: PluginPreview;
  onCancel: () => void;
  onInstall: () => void;
}) {
  const t = useI18n();
  const [isScriptShown, setIsScriptShown] = createSignal(false);

  const isExport = () => props.preview.plugin.type === 'export';

  const facts = (): PluginFact[] => {
    const { plugin } = props.preview;
    const claim = (label: string, value: string | undefined) => ({
      label,
      value: value || t('plugins.notStated'),
    });
    return [
      claim(t('plugins.nameLabel'), plugin.name),
      claim(t('plugins.typeLabel'), isExport() ? t('plugins.typeExport') : t('plugins.typeImport')),
      claim(t('plugins.versionLabel'), plugin.version),
      claim(t('plugins.authorLabel'), plugin.author),
      claim(t('plugins.extensionsLabel'), formatExtensions(plugin.file_extensions)),
      claim(t('plugins.descriptionLabel'), plugin.description),
      claim(t('plugins.homepageLabel'), plugin.homepage),
      claim(t('plugins.idLabel'), plugin.id),
    ];
  };

  const replaced = () => {
    const { replaces } = props.preview;
    if (!replaces) return null;
    const { plugin, file_name } = replaces;
    if (!plugin) return t('plugins.replacesBroken', { file: visibleText(file_name) });
    return t('plugins.replaces', {
      name: visibleText(plugin.name),
      version: visibleText(plugin.version || t('plugins.notStated')),
    });
  };

  return (
    <div class="space-y-4">
      <Dialog.Title class="text-lg font-semibold">
        {replaced() ? t('plugins.replaceTitle') : t('plugins.installTitle')}
      </Dialog.Title>
      <Dialog.Description class="text-sm text-secondary">
        {t('plugins.unverified')}
      </Dialog.Description>

      <PluginFacts facts={facts()} class="space-y-1 text-sm" />

      <Show when={replaced()}>
        {(text) => (
          <p class="text-sm text-primary break-words" data-testid="plugin-install-replaces">
            {text()}
          </p>
        )}
      </Show>

      <Show when={isExport()}>
        <p
          class="rounded-md border border-warning bg-warning p-3 text-sm text-warning"
          data-testid="plugin-install-export-warning"
        >
          {t('plugins.exportWarning')}
        </p>
      </Show>

      <button
        type="button"
        class="text-sm text-secondary underline hover:text-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
        aria-expanded={isScriptShown() ? 'true' : 'false'}
        aria-controls={isScriptShown() ? 'plugin-install-script' : undefined}
        onClick={() => setIsScriptShown((shown) => !shown)}
        data-testid="plugin-install-view-script"
      >
        {isScriptShown() ? t('plugins.hideScript') : t('plugins.showScript')}
      </button>
      <Show when={isScriptShown()}>
        <pre
          id="plugin-install-script"
          class="max-h-64 overflow-auto rounded-md border border-primary bg-tertiary p-3 text-xs text-primary select-text"
          tabindex={0}
          data-testid="plugin-install-script"
        >
          {visibleText(props.preview.source)}
        </pre>
      </Show>

      <div class="flex justify-end gap-3">
        <button
          type="button"
          class="px-4 py-2 text-sm font-medium text-secondary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500"
          onClick={() => props.onCancel()}
        >
          {t('common.cancel')}
        </button>
        <button
          type="button"
          class="px-4 py-2 text-sm font-medium interactive-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2"
          onClick={() => props.onInstall()}
          data-testid="plugin-install-confirm"
        >
          {replaced() ? t('plugins.replace') : t('plugins.install')}
        </button>
      </div>
    </div>
  );
}
