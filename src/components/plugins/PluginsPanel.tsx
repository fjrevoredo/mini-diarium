import { createEffect, createSignal, For, Show, type Accessor } from 'solid-js';
import * as tauri from '../../lib/tauri';
import type { PluginOverview, PluginPreview } from '../../lib/tauri';
import { open, openUrlSuppressingFocusLoss, suppressFocusLossLock } from '../../lib/dialog';
import { createImmediateBoolean } from '../../lib/createImmediateValue';
import { mapTauriError } from '../../lib/errors';
import { visibleText } from '../../lib/untrusted-text';
import { confirmInApp } from '../../state/confirm-dialog';
import { changePlugins, pluginsVersion } from '../../state/plugins';
import { isFlatpak, loadPlatformInfo } from '../../state/platform';
import { useI18n } from '../../i18n';
import InstallPluginDialog from './InstallPluginDialog';
import { FailureRow, PluginRow } from './PluginRows';

// Buttons use `aria-disabled`: a disabled button loses the focus, and then a dialog cannot give it
// back when it closes. `run` ignores a click while an action runs.
const secondaryButton =
  'px-3 py-1.5 text-sm font-medium text-secondary bg-primary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 aria-[disabled=true]:opacity-50 aria-[disabled=true]:cursor-not-allowed';

const CATALOG_URL = 'https://fenmark.app/plugins/';

interface InstallRequest {
  filePath: string;
  preview: PluginPreview;
}

/**
 * The plugins of the app: list, install, remove and reload. Needs no unlocked journal.
 *
 * Nothing here logs an error: its message can hold text of a script, and the log goes into the
 * debug dump. The backend logs the code of the error.
 */
export default function PluginsPanel(props: { isVisible: Accessor<boolean> }) {
  const t = useI18n();
  const [overview, setOverview] = createSignal<PluginOverview | null>(null);
  /** Read synchronously, so that a double click does not start an action two times. */
  const [busy, setBusy] = createImmediateBoolean(false);
  const [error, setError] = createSignal<string | null>(null);
  const [notice, setNotice] = createSignal<string | null>(null);
  const [request, setRequest] = createSignal<InstallRequest | null>(null);
  /** Changes when the panel closes, so that an old action does not change a new view. */
  let visit = 0;

  createEffect(
    () => props.isVisible(),
    (visible) => {
      if (!visible) return;
      setError(null);
      setNotice(null);
      setRequest(null);
      // Without the answer, only the Flatpak hint is missing.
      loadPlatformInfo().catch(() => {});
      return () => {
        visit++;
      };
    },
  );

  createEffect(
    () => (props.isVisible() ? pluginsVersion() : null),
    (version) => {
      if (version === null) return;
      let current = true;
      tauri.listPlugins().then(
        (result) => {
          if (current) setOverview(result);
        },
        (err: unknown) => {
          if (current) setError(mapTauriError(err, t));
        },
      );
      return () => {
        current = false;
      };
    },
  );

  const installed = () => overview()?.plugins.filter((plugin) => !plugin.builtin) ?? [];
  const builtIn = () => overview()?.plugins.filter((plugin) => plugin.builtin) ?? [];
  const failures = () => overview()?.failures ?? [];

  /** `isCurrent` is `false` when the panel closed in the meantime. */
  const run = async (action: (isCurrent: () => boolean) => Promise<void>) => {
    if (busy()) return;
    const started = visit;
    const isCurrent = () => started === visit;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await action(isCurrent);
    } catch (err) {
      if (isCurrent()) setError(mapTauriError(err, t));
    } finally {
      // Also when the panel closed: until then, the action still runs.
      setBusy(false);
    }
  };

  const handleSelectFile = () =>
    run(async (isCurrent) => {
      const filePath = await open({
        multiple: false,
        title: t('plugins.fileDialogTitle'),
        filters: [{ name: 'Rhai', extensions: ['rhai'] }],
      });
      if (typeof filePath !== 'string' || !isCurrent()) return;
      const preview = await tauri.inspectPluginFile(filePath);
      if (isCurrent()) setRequest({ filePath, preview });
    });

  const handleInstall = () => {
    const accepted = request();
    if (!accepted) return;
    const { filePath, preview } = accepted;
    setRequest(null);
    void run(async (isCurrent) => {
      await changePlugins(() =>
        tauri.installPlugin(filePath, preview.fingerprint, preview.replaces !== null),
      );
      if (isCurrent())
        setNotice(t('plugins.installed', { name: visibleText(preview.plugin.name) }));
    });
  };

  /** The other rows with the same ID. The backend removes all files of an ID. */
  const othersWithId = (id: string, rawName: string) => {
    const names = [
      ...installed().flatMap((plugin) => (plugin.id === id ? [plugin.name] : [])),
      ...failures().flatMap((failure) => (failure.id === id ? [failure.file_name] : [])),
    ];
    const own = names.indexOf(rawName);
    if (own >= 0) names.splice(own, 1);
    return names.map(visibleText).join(', ');
  };

  const handleRemove = (id: string, rawName: string) =>
    run(async (isCurrent) => {
      const name = visibleText(rawName);
      const others = othersWithId(id, rawName);
      const question = others
        ? t('plugins.confirmRemoveDuplicate', { name, others })
        : t('plugins.confirmRemove', { name });
      const confirmed = await confirmInApp(question, {
        title: t('plugins.remove'),
        confirmLabel: t('plugins.remove'),
      });
      if (!confirmed || !isCurrent()) return;
      await changePlugins(() => tauri.removePlugin(id));
      if (isCurrent()) setNotice(t('plugins.removed', { name }));
    });

  const handleReload = () =>
    run(async (isCurrent) => {
      await changePlugins(() => tauri.reloadPlugins());
      if (isCurrent()) setNotice(t('plugins.reloaded'));
    });

  const handleOpenFolder = () =>
    run(async () => {
      suppressFocusLossLock();
      await tauri.revealPluginsFolder();
    });

  return (
    <div class="space-y-6" data-testid="plugins-panel">
      <div class="space-y-3">
        <p class="text-sm text-secondary">{t('plugins.intro')}</p>
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            class="px-3 py-1.5 text-sm font-medium interactive-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 aria-[disabled=true]:opacity-50 aria-[disabled=true]:cursor-not-allowed"
            aria-disabled={busy() ? 'true' : undefined}
            onClick={() => void handleSelectFile()}
            data-testid="plugins-install"
          >
            {t('plugins.installFromFile')}
          </button>
          <button
            type="button"
            class={secondaryButton}
            aria-disabled={busy() ? 'true' : undefined}
            onClick={() => void handleOpenFolder()}
            data-testid="plugins-open-folder"
          >
            {t('plugins.openFolder')}
          </button>
          <button
            type="button"
            class={secondaryButton}
            aria-disabled={busy() ? 'true' : undefined}
            onClick={() => void handleReload()}
            data-testid="plugins-reload"
          >
            {t('plugins.reload')}
          </button>
          <button
            type="button"
            class={secondaryButton}
            title={t('about.opensInBrowser')}
            onClick={() => openUrlSuppressingFocusLoss(CATALOG_URL)}
            data-testid="plugins-find-more"
          >
            {t('plugins.findMore')}
          </button>
        </div>
        <p class="text-xs text-tertiary">{t('plugins.reloadHint')}</p>
        <Show when={isFlatpak()}>
          <p class="text-xs text-tertiary" data-testid="plugins-flatpak">
            {t('plugins.flatpakHint')}
          </p>
        </Show>
        <Show when={error()}>
          <p class="text-xs text-error break-words" role="alert" data-testid="plugins-error">
            {error()}
          </p>
        </Show>
        <Show when={notice()}>
          <p class="text-xs text-success break-words" role="status" data-testid="plugins-notice">
            {notice()}
          </p>
        </Show>
      </div>

      <Show when={overview()}>
        <Show when={failures().length > 0}>
          <section>
            <h3 class="text-sm font-medium text-primary mb-3">{t('plugins.failedTitle')}</h3>
            <ul class="space-y-2">
              <For each={failures()}>
                {(failure) => (
                  <FailureRow
                    failure={failure}
                    disabled={busy()}
                    onRemove={() => void handleRemove(failure.id, failure.file_name)}
                  />
                )}
              </For>
            </ul>
          </section>
        </Show>
        <section>
          <h3 class="text-sm font-medium text-primary mb-3">{t('plugins.installedTitle')}</h3>
          <Show
            when={installed().length > 0}
            fallback={<p class="text-sm text-secondary">{t('plugins.noneInstalled')}</p>}
          >
            <ul class="space-y-2">
              <For each={installed()}>
                {(plugin) => (
                  <PluginRow
                    plugin={plugin}
                    disabled={busy()}
                    onRemove={() => void handleRemove(plugin.id, plugin.name)}
                  />
                )}
              </For>
            </ul>
          </Show>
        </section>
        <section>
          <h3 class="text-sm font-medium text-primary mb-3">{t('plugins.builtInTitle')}</h3>
          <ul class="space-y-2">
            <For each={builtIn()}>{(plugin) => <PluginRow plugin={plugin} />}</For>
          </ul>
        </section>
      </Show>

      <InstallPluginDialog
        preview={props.isVisible() ? (request()?.preview ?? null) : null}
        onCancel={() => setRequest(null)}
        onInstall={handleInstall}
      />
    </div>
  );
}
