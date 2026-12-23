import { createSignal, onSettled, For, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import * as tauri from '../../lib/tauri';
import type { BackupPlaces, ExternalBackupState } from '../../lib/tauri';
import { open } from '../../lib/dialog';
import { isDamagedBackupList } from '../../lib/errors';
import { createLogger } from '../../lib/logger';
import { useI18n, type T } from '../../i18n';
import BackupPlace from './BackupPlace';
import { isFlatpak, loadPlatformInfo } from '../../state/platform';

const log = createLogger('BackupFolder');

/** Why the selected folder cannot take backups now, or `null` when nothing is wrong. */
export function describeFolderProblem(
  external: ExternalBackupState | null | undefined,
  t: T,
): string | null {
  switch (external?.status) {
    case 'unavailable':
      return t('prefs.backups.folder.statusUnavailable');
    case 'not_our_store':
      return t('prefs.backups.folder.statusNotOurs');
    case 'full':
      return t('prefs.backups.folder.statusFull');
    case 'denied':
      return t('prefs.backups.folder.statusDenied');
    case 'corrupt':
      return t('prefs.backups.folder.statusCorrupt');
    default:
      return null;
  }
}

/** A result line, with the place of the backups that it is about. */
interface Notice {
  text: string;
  path?: string | null;
}

interface FolderRequest {
  /** `null` is the default folder. */
  folder: string | null;
  move: boolean;
}

interface BackupFolderSectionProps {
  journalId: string;
  external: ExternalBackupState | null;
  /** `null` until it is read, and always on the lock screen. */
  places: BackupPlaces | null;
  hasBackups: boolean;
  /** Lock screen: no path and no control that changes the folder. */
  reduced?: boolean;
  busy: boolean;
  /**
   * Runs an action of the panel. It blocks the other actions, and gives a check that is
   * `false` when the panel shows another journal or is closed.
   */
  run: (action: (isCurrent: () => boolean) => Promise<void>) => Promise<void>;
  reload: () => Promise<void>;
  onError: (message: string) => void;
  formatInstant: (iso: string) => string;
}

/** The folder of the user backups: where it is, its state, and the controls to change it. */
export default function BackupFolderSection(props: BackupFolderSectionProps) {
  const t = useI18n();
  const [changing, setChanging] = createSignal(false);
  const [moveOffer, setMoveOffer] = createSignal<string | null | undefined>(undefined);
  const [rebuildOffer, setRebuildOffer] = createSignal<FolderRequest | null>(null);
  const [notices, setNotices] = createSignal<Notice[]>([]);

  onSettled(() => {
    if (props.reduced) return;
    void loadPlatformInfo().catch((err) => log.error('Failed to read platform info:', err));
  });

  const describeChange = (
    change: tauri.BackupFolderChange,
    previous: string | null | undefined,
  ): Notice[] => {
    const lines: Notice[] = change.changed ? [{ text: t('prefs.backups.folder.changed') }] : [];
    if (change.moved)
      lines.push({ text: t('prefs.backups.folder.movedCount', { count: change.moved }) });
    if (change.left)
      lines.push({
        text: t('prefs.backups.folder.leftCount', { count: change.left }),
        path: previous,
      });
    if (change.old_unavailable)
      lines.push({ text: t('prefs.backups.folder.oldUnavailable'), path: previous });
    for (const warning of change.warnings) {
      lines.push({
        text: t(
          warning === 'local_only'
            ? 'prefs.backups.folder.warnLocalOnly'
            : 'prefs.backups.folder.warnAppData',
        ),
      });
    }
    return lines;
  };

  const change = (request: FolderRequest, rebuild = false) => {
    setMoveOffer(undefined);
    setRebuildOffer(null);
    setNotices([]);
    const previous = props.places?.user;
    return props.run(async (isCurrent) => {
      setChanging(true);
      try {
        const result = await tauri.setUserBackupsFolder(
          props.journalId,
          request.folder,
          request.move,
          rebuild,
        );
        if (!isCurrent()) return;
        setNotices(describeChange(result, previous));
        await props.reload();
      } catch (err) {
        if (!isCurrent()) return;
        if (!rebuild && isDamagedBackupList(err)) setRebuildOffer(request);
        else throw err;
      } finally {
        if (isCurrent()) setChanging(false);
      }
    });
  };

  const select = (target: string | null) => {
    // The current folder again is a repair, and a repair moves nothing.
    const isRepair = target !== null && target === props.places?.selected;
    if (props.hasBackups && !isRepair) setMoveOffer(target);
    else void change({ folder: target, move: false });
  };

  const handleChoose = async () => {
    const journalId = props.journalId;
    const selected = await open({
      directory: true,
      multiple: false,
      title: t('prefs.backups.folder.dialogTitle'),
    });
    if (typeof selected !== 'string' || props.journalId !== journalId || props.busy) return;
    select(selected);
  };

  const handleRetry = () =>
    props.run(async (isCurrent) => {
      await tauri.refreshUserBackups();
      if (isCurrent()) await props.reload();
    });

  const problem = () => describeFolderProblem(props.external, t);
  const waiting = () => problem() !== null || (props.external?.pending ?? 0) > 0;

  const secondaryButton =
    'px-3 py-1.5 text-sm font-medium text-secondary bg-primary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed';

  return (
    <div class="space-y-2" data-testid="backup-folder-section">
      <h3 class="text-sm font-medium text-primary">{t('prefs.backups.folder.title')}</h3>
      <Show
        when={!props.reduced}
        fallback={<p class="text-sm text-secondary">{t('prefs.backups.folder.lockedNote')}</p>}
      >
        <div class="space-y-1" data-testid="backup-folder-path">
          <Show when={!props.external}>
            <p class="text-sm text-secondary">{t('prefs.backups.folder.default')}</p>
          </Show>
          <BackupPlace path={props.places?.user} />
        </div>
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            class={secondaryButton}
            disabled={props.busy}
            onClick={() => void handleChoose()}
            data-testid="backup-folder-change"
          >
            {t('prefs.backups.folder.change')}
          </button>
          <Show when={props.external}>
            <button
              type="button"
              class={secondaryButton}
              disabled={props.busy}
              onClick={() => select(null)}
              data-testid="backup-folder-default"
            >
              {t('prefs.backups.folder.useDefault')}
            </button>
          </Show>
        </div>
        <Show when={props.external}>
          <p class="text-xs text-tertiary leading-relaxed">
            {t('prefs.backups.folder.visibleNote')}
          </p>
        </Show>
        <Show when={isFlatpak()}>
          <p class="text-xs text-tertiary leading-relaxed" data-testid="backup-folder-flatpak">
            {t('prefs.backups.folder.flatpakHint')}
          </p>
        </Show>
        <Show when={changing()}>
          <p class="text-sm text-secondary" role="status">
            {t('prefs.backups.folder.changing')}
          </p>
        </Show>
        <Show when={notices().length > 0}>
          <div
            role="status"
            class="rounded-md border border-primary bg-tertiary p-3 space-y-1 text-sm text-primary"
            data-testid="backup-folder-notices"
          >
            <For each={notices()}>
              {(line) => (
                <div>
                  <p>{line.text}</p>
                  <BackupPlace path={line.path} />
                </div>
              )}
            </For>
          </div>
        </Show>
      </Show>

      <Show when={props.external}>
        {(state) => (
          <div class="space-y-1">
            <Show when={waiting()}>
              <div
                class="rounded-md border border-primary bg-tertiary p-3 space-y-1"
                data-testid="backup-folder-waiting"
              >
                <p class="text-sm font-medium text-primary">
                  {state().copying
                    ? t('prefs.backups.folder.copying')
                    : t('prefs.backups.folder.waiting')}
                </p>
                <Show when={state().pending > 0}>
                  <p class="text-xs text-secondary">
                    {t('prefs.backups.folder.waitingCount', { count: state().pending })}
                  </p>
                  <BackupPlace path={props.places?.waiting?.path} />
                </Show>
                <button
                  type="button"
                  class={secondaryButton}
                  disabled={props.busy || state().copying}
                  onClick={() => void handleRetry()}
                  data-testid="backup-folder-retry"
                >
                  {t('prefs.backups.folder.tryAgain')}
                </button>
              </div>
            </Show>
            <p class="text-xs text-tertiary" data-testid="backup-folder-last-copy">
              {state().last_copy_at
                ? t('prefs.backups.folder.lastCopy', {
                    when: props.formatInstant(state().last_copy_at as string),
                  })
                : t('prefs.backups.folder.lastCopyNever')}
            </p>
          </div>
        )}
      </Show>

      <ChoiceDialog
        open={moveOffer() !== undefined}
        title={t('prefs.backups.folder.moveTitle')}
        message={t('prefs.backups.folder.moveMessage')}
        place={props.places?.user}
        onCancel={() => setMoveOffer(undefined)}
        choices={[
          {
            label: t('prefs.backups.folder.move'),
            testId: 'backup-folder-move',
            onSelect: () => void change({ folder: moveOffer() ?? null, move: true }),
          },
          {
            label: t('prefs.backups.folder.leave'),
            testId: 'backup-folder-leave',
            onSelect: () => void change({ folder: moveOffer() ?? null, move: false }),
          },
        ]}
      />
      <ChoiceDialog
        open={rebuildOffer() !== null}
        title={t('prefs.backups.folder.rebuildTitle')}
        message={t('prefs.backups.folder.rebuildMessage')}
        onCancel={() => setRebuildOffer(null)}
        choices={[
          {
            label: t('prefs.backups.folder.rebuild'),
            testId: 'backup-folder-rebuild',
            onSelect: () => {
              const request = rebuildOffer();
              if (request) void change(request, true);
            },
          },
        ]}
      />
    </div>
  );
}

interface ChoiceDialogProps {
  open: boolean;
  title: string;
  message: string;
  place?: string | null;
  /** The first choice gets the initial focus. */
  choices: { label: string; testId: string; onSelect: () => void }[];
  onCancel: () => void;
}

function ChoiceDialog(props: ChoiceDialogProps) {
  const t = useI18n();
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onCancel();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center">
          <Dialog.Content
            onKeyDown={(e) => {
              // Escape closes this dialog only, not Preferences behind it.
              if (e.key === 'Escape') {
                e.stopPropagation();
                props.onCancel();
              }
            }}
            class="max-h-full overflow-y-auto max-w-md bg-primary text-primary p-6 rounded-lg shadow-lg space-y-4"
          >
            <Dialog.Title class="font-semibold">{props.title}</Dialog.Title>
            <Dialog.Description class="text-sm">{props.message}</Dialog.Description>
            <BackupPlace path={props.place} />
            <div class="flex flex-wrap gap-2">
              <For each={props.choices}>
                {(choice, index) => (
                  <button
                    type="button"
                    class={
                      index() === 0
                        ? 'interactive-primary rounded-md px-3 py-2 text-sm'
                        : 'border border-primary rounded-md px-3 py-2 text-sm hover:bg-hover'
                    }
                    data-testid={choice.testId}
                    onClick={() => choice.onSelect()}
                  >
                    {choice.label}
                  </button>
                )}
              </For>
              <button type="button" class="px-3 py-2 text-sm" onClick={() => props.onCancel()}>
                {t('common.cancel')}
              </button>
            </div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
