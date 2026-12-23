import { Show } from 'solid-js';
import type { PluginDetails, PluginFailure } from '../../lib/tauri';
import { describePluginFailure } from '../../lib/plugin-errors';
import { visibleText } from '../../lib/untrusted-text';
import { useI18n } from '../../i18n';
import PluginFacts, { formatExtensions, type PluginFact } from './PluginFacts';

const rowClass = 'flex items-start justify-between gap-3 rounded-md border border-primary p-3';

interface PluginRowProps {
  plugin: PluginDetails;
  disabled?: boolean;
  /** Without it, the row has no Remove button. */
  onRemove?: () => void;
}

/** A plugin that Import or Export offers. */
export function PluginRow(props: PluginRowProps) {
  const t = useI18n();

  const facts = (): PluginFact[] => {
    const all: [string, string | undefined][] = [
      [t('plugins.versionLabel'), props.plugin.version],
      [t('plugins.authorLabel'), props.plugin.author],
      [t('plugins.extensionsLabel'), formatExtensions(props.plugin.file_extensions)],
    ];
    return all.flatMap(([label, value]) => (value ? [{ label, value }] : []));
  };

  return (
    <li class={rowClass} data-testid="plugins-item">
      <div class="min-w-0 space-y-1">
        <p class="text-sm font-medium text-primary break-words">
          {visibleText(props.plugin.name)}{' '}
          <span class="rounded bg-tertiary px-1.5 py-0.5 text-xs font-normal text-secondary">
            {props.plugin.type === 'export' ? t('plugins.typeExport') : t('plugins.typeImport')}
          </span>
        </p>
        <Show when={facts().length > 0}>
          <PluginFacts facts={facts()} class="flex flex-wrap gap-x-4 gap-y-1 text-xs" />
        </Show>
        <Show when={!props.plugin.builtin && props.plugin.type === 'export'}>
          <p class="text-xs text-warning">{t('plugins.exportAccess')}</p>
        </Show>
      </div>
      <Show when={props.onRemove}>
        {(onRemove) => (
          <RemoveButton
            name={props.plugin.name}
            disabled={props.disabled}
            onRemove={() => onRemove()()}
          />
        )}
      </Show>
    </li>
  );
}

interface FailureRowProps {
  failure: PluginFailure;
  disabled: boolean;
  onRemove: () => void;
}

/** A script that is not loaded, with the reason. */
export function FailureRow(props: FailureRowProps) {
  const t = useI18n();
  return (
    <li class={rowClass} data-testid="plugins-failure">
      <div class="min-w-0 space-y-1">
        <p class="text-sm font-medium text-primary break-words">
          {visibleText(props.failure.file_name)}
        </p>
        <p class="text-xs text-error break-words">
          {describePluginFailure(props.failure.reason, t)}
        </p>
      </div>
      <RemoveButton
        name={props.failure.file_name}
        disabled={props.disabled}
        onRemove={props.onRemove}
      />
    </li>
  );
}

function RemoveButton(props: { name: string; disabled?: boolean; onRemove: () => void }) {
  const t = useI18n();
  return (
    <button
      type="button"
      class="shrink-0 text-sm text-destructive hover:underline focus:outline-none focus:ring-2 focus:ring-red-500 aria-[disabled=true]:opacity-50 aria-[disabled=true]:cursor-not-allowed"
      aria-label={t('plugins.removeAria', { name: visibleText(props.name) })}
      aria-disabled={props.disabled ? 'true' : undefined}
      onClick={() => props.onRemove()}
      data-testid="plugins-remove"
    >
      {t('plugins.remove')}
    </button>
  );
}
