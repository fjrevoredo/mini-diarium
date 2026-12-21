import { Show } from 'solid-js';
import { useI18n } from '../../i18n';

/** Where some backups are. The path can be selected with one click, to copy it. */
export default function BackupPlace(props: { path: string | null | undefined }) {
  const t = useI18n();
  return (
    <Show when={props.path}>
      <p class="text-xs text-secondary" data-testid="backup-place">
        {t('prefs.backups.location')} <span class="break-all select-all">{props.path}</span>
      </p>
    </Show>
  );
}
