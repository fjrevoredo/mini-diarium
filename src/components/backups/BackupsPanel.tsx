import { createSignal, createEffect, onSettled, Show, For } from 'solid-js';
import { listen } from '@tauri-apps/api/event';
import { Dialog } from '../ui/Dialog';
import * as tauri from '../../lib/tauri';
import type { BackupHealth, ListedSnapshot, SnapshotMeta, SnapshotTrigger } from '../../lib/tauri';
import { mapTauriError } from '../../lib/errors';
import { useI18n, type T } from '../../i18n';
import { preferences } from '../../state/preferences';
import { journals, activeJournalId } from '../../state/journals';
import { executeCleanupCallbacks } from '../../state/entries';
import { refreshAfterRestore } from '../../state/session';
import { drainEditor, reconcileRestore } from '../../state/editorSession';
import { sessionLost } from '../../state/auth';
import { cancelJobForTransition } from '../../state/jobs';
import { confirmInApp } from '../../state/confirm-dialog';
import { createLogger } from '../../lib/logger';
import BackupPlace from './BackupPlace';
import BackupFolderSection, { describeFolderProblem } from './BackupFolderSection';
import BackupInspectDialog from './BackupInspectDialog';

const log = createLogger('BackupsPanel');

/**
 * The Backups panel, shared by Preferences → Backups and the unlock screen.
 *
 * Except for a restore, the actions here act on the backups and on their folder, never on
 * entries.
 *
 * `reduced` is the pre-auth mode. The *payload* is identical — snapshot metadata needs no
 * key, which is the whole reason a pre-auth view is possible — so the difference is which
 * command supplies it, that every action requiring the master key is disabled with a reason
 * attached, and that the rendering additionally withholds entry counts and date ranges. That
 * last part is disclosure, not capability: the locked screen shows dates, ages, triggers,
 * sizes and health only, so a passer-by learns that backups exist without learning how much
 * has been written and over what span. That is also why this lives outside `preferences/`:
 * TODO-0094's locked-journal debug dump needs the same affordance.
 */
interface BackupsPanelProps {
  /** Re-run the load whenever this flips to true (overlay opened, view shown). */
  isVisible: () => boolean;
  /** Pre-auth mode: read without a key, disable everything that needs one. */
  reduced?: boolean;
}

/** Bytes as a short human-readable string. Locale-independent by design — the unit is the
 * information, and a translated "GB" buys nothing while risking a wrong unit. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

/**
 * Renders a snapshot's required-credential hint from its `auth_slot_types` — driven entirely
 * by the manifest, no IPC of its own (finding B-11, Task 5.2). `auto` is filtered out: it is
 * already covered by the local-only notice (scenario UX-7), so a second hint here would be
 * redundant. Returns `null` when nothing remains to say, including for the legitimately empty
 * array a pre-auth-slot v1/v2 snapshot carries.
 */
export function describeRequiredCredential(authSlotTypes: string[], t: T): string | null {
  const labels = [
    ...new Set(
      authSlotTypes
        .filter((type) => type !== 'auto')
        .map((type) =>
          type === 'password' ? t('prefs.security.password') : t('prefs.security.keyFile'),
        ),
    ),
  ];
  if (labels.length === 0) return null;
  return t('prefs.backups.requiredCredentialHint', {
    credentials: labels.join(` ${t('common.or')} `),
  });
}

/** Renders a snapshot's trigger as translated prose. */
export function describeTrigger(trigger: SnapshotTrigger, t: T): string {
  if (typeof trigger === 'object') {
    return t('prefs.backups.triggerDestructive', { operation: trigger.destructive });
  }
  switch (trigger) {
    case 'unlock':
      return t('prefs.backups.triggerUnlock');
    case 'lock':
      return t('prefs.backups.triggerLock');
    case 'migration':
      return t('prefs.backups.triggerMigration');
    case 'manual':
      return t('prefs.backups.triggerManual');
    case 'pre_restore':
      return t('prefs.backups.triggerPreRestore');
    default:
      return t('prefs.backups.triggerAdopted');
  }
}

export default function BackupsPanel(props: BackupsPanelProps) {
  const t = useI18n();

  const [overview, setOverview] = createSignal<tauri.BackupOverview | null>(null);
  const [places, setPlaces] = createSignal<tauri.BackupPlaces | null>(null);
  const [deleteOffer, setDeleteOffer] = createSignal<string | null>(null);
  const [inspectRef, setInspectRef] = createSignal<tauri.BackupRef | null>(null);
  const [isLoading, setIsLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [successMessage, setSuccessMessage] = createSignal<string | null>(null);
  const [busyAction, setBusyAction] = createSignal<'backup' | 'verify' | 'restore' | null>(null);
  const [busyFile, setBusyFile] = createSignal<tauri.BackupRef | null>(null);
  // Gates every mutating action panel-wide, not just the row a specific action targets — a
  // restore in flight on one snapshot must also block create/verify/delete on every other
  // row, not just re-clicking that same row's own buttons.
  const [panelBusy, setPanelBusy] = createSignal(false);
  const [inspecting, setInspecting] = createSignal<SnapshotMeta | null>(null);

  const isAutoProtected = () =>
    journals().find((j) => j.id === activeJournalId())?.auto_protected ?? false;

  // A slow, stale in-flight refresh must never overwrite the result of a more recent one (e.g.
  // the initial visibility-triggered load racing a post-mutation refresh) — only the call that
  // is still the latest generation when its await settles is allowed to touch state.
  let loadGeneration = 0;
  let panelGeneration = 0;
  const capturePanel = () => {
    const generation = panelGeneration;
    const id = activeJournalId();
    return () => generation === panelGeneration && id === activeJournalId() && props.isVisible();
  };

  /** `quiet` keeps the list on the screen, for a refresh that the user did not start. */
  const load = async (quiet = false) => {
    const myGeneration = ++loadGeneration;
    if (!quiet) setIsLoading(true);
    if (!quiet) setError(null);
    try {
      const data = await (props.reduced
        ? tauri.listBackupsUnauthenticated()
        : tauri.getBackupOverview());
      if (myGeneration !== loadGeneration) return;
      setOverview(data);
      // The lock screen shows no path.
      if (props.reduced || !data.journal_id) return;
      const found = await tauri.getBackupPlaces(data.journal_id);
      if (myGeneration === loadGeneration) setPlaces(found);
    } catch (err) {
      if (myGeneration !== loadGeneration) return;
      setError(mapTauriError(err, t));
    } finally {
      if (myGeneration === loadGeneration) {
        setIsLoading(false);
      }
    }
  };

  createEffect(
    () => [props.isVisible(), activeJournalId()] as const,
    ([isVisible]) => {
      ++loadGeneration;
      ++panelGeneration;
      setInspectRef(null);
      setSuccessMessage(null);
      setError(null);
      setBusyFile(null);
      setBusyAction(null);
      setPanelBusy(false);
      setOverview(null);
      setPlaces(null);
      setDeleteOffer(null);
      setInspecting(null);
      if (isVisible) void load();
    },
  );

  onSettled(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<string>('backups-changed', (event) => {
      if (props.isVisible() && event.payload === overview()?.journal_id) void load(true);
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch((err) => log.error('Failed to register the backups listener:', err));
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  /**
   * Runs one action: blocks the others, clears old messages and shows an error. `busy` names
   * the control that shows the progress.
   */
  const run = async (
    action: (isCurrent: () => boolean) => Promise<void>,
    busy?: { action: 'backup' | 'verify' | 'restore'; file?: tauri.BackupRef },
  ) => {
    const current = capturePanel();
    setBusyAction(busy?.action ?? null);
    setBusyFile(busy?.file ?? null);
    setPanelBusy(true);
    setError(null);
    setSuccessMessage(null);
    try {
      await action(current);
    } catch (err) {
      if (current()) setError(mapTauriError(err, t));
    } finally {
      if (current()) {
        setBusyAction(null);
        setBusyFile(null);
        setPanelBusy(false);
      }
    }
  };

  const handleBackUpNow = () =>
    run(
      async (current) => {
        const { pending } = await tauri.createBackupNow();
        if (!current()) return;
        await load();
        if (current() && pending) setSuccessMessage(t('prefs.backups.folder.createdWaiting'));
      },
      { action: 'backup' },
    );

  const handleVerify = (ref: tauri.BackupRef) =>
    run(
      async (current) => {
        await tauri.verifyBackup(ref);
        if (current()) await load();
      },
      { action: 'verify', file: ref },
    );

  /**
   * Asks in the app. Never `window.confirm`: Tauri replaces it with a function that returns a
   * promise, so a plain check of the result is always true. The panel stays busy meanwhile,
   * because only one question can be open.
   */
  const confirmAction = async (message: string, action: string) => {
    const current = capturePanel();
    setPanelBusy(true);
    const confirmed = await confirmInApp(message, { title: action, confirmLabel: action });
    if (!current()) return false;
    setPanelBusy(false);
    return confirmed;
  };

  const handleDelete = async (ref: tauri.BackupRef) => {
    const confirmed = await confirmAction(
      (ref.store === 'safety' ? t('prefs.backups.safetyHint') + ' ' : '') +
        t('prefs.backups.confirmDelete'),
      t('prefs.backups.delete'),
    );
    if (!confirmed) return;
    await run(async (current) => {
      await tauri.deleteBackup(ref);
      if (current()) await load();
    });
  };

  const handleRestore = async (snapshot: SnapshotMeta, ref: tauri.BackupRef) => {
    // UX-2: name the snapshot, warn that entries written since will be replaced, and state
    // that a safety snapshot is taken first — before anything happens, not after.
    const confirmed = await confirmAction(
      t('prefs.backups.confirmRestore', { when: formatInstant(snapshot.created_at) }),
      t('prefs.backups.restore'),
    );
    if (!confirmed) return;

    await run(
      async (current) => {
        // Flush any pending edit into the live journal first, so it is captured by the safety
        // snapshot the backend takes before swapping the file. Without this, unsaved typing
        // would simply vanish — captured by neither the restored content nor the safety copy.
        cancelJobForTransition();
        const result = await drainEditor(async () => {
          await executeCleanupCallbacks();
          return reconcileRestore(() => tauri.restoreBackup(ref), refreshAfterRestore, sessionLost);
        });
        // `load()` catches and reports its own errors via `error()` — it never throws, so a
        // failed list refresh cannot be conflated with a failed restore below.
        if (!current()) return;
        await load();

        if (!current() || overview()?.journal_key !== ref.journal_key) return;
        // Named directly from the restore result, not by searching the just-reloaded
        // `snapshots()` list — that reload can fail (or simply not have run yet) even though
        // the restore itself, and the safety snapshot it took, already committed (Task A4).
        // Falls back to the generic message only when the field is genuinely absent, which
        // means the attempt was aborted before a safety snapshot was ever taken.
        setSuccessMessage(
          result.safety_snapshot_created_at
            ? t('prefs.backups.restoreSuccess', {
                when: formatInstant(snapshot.created_at),
                safetyWhen: formatInstant(result.safety_snapshot_created_at),
              })
            : t('prefs.backups.restoreSuccessGeneric', {
                when: formatInstant(snapshot.created_at),
              }),
        );
      },
      { action: 'restore', file: ref },
    );
  };

  const handleReveal = async (store: tauri.StoreKind) => {
    const current = capturePanel();
    setError(null);
    try {
      const data = overview();
      if (data) await tauri.revealBackupsFolder(data.journal_key, store);
    } catch (err) {
      if (current()) setError(mapTauriError(err, t));
    }
  };

  const locale = () => preferences().language || 'en';

  const formatInstant = (iso: string) => {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' });
  };

  const formatAge = (iso: string) => {
    const then = new Date(iso).getTime();
    if (Number.isNaN(then)) return '';
    const seconds = Math.round((then - Date.now()) / 1000);
    const rtf = new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' });
    const scales: [Intl.RelativeTimeFormatUnit, number][] = [
      ['year', 31536000],
      ['month', 2592000],
      ['day', 86400],
      ['hour', 3600],
      ['minute', 60],
    ];
    for (const [unit, size] of scales) {
      if (Math.abs(seconds) >= size) return rtf.format(Math.round(seconds / size), unit);
    }
    return rtf.format(Math.round(seconds), 'second');
  };

  /**
   * The single worst thing true of the backups right now, or `null` when all is well.
   * Ordered by how much it costs the user: a folder that cannot be used means no backups
   * at all, a failed attempt means no *new* backups, an exceeded budget only means the
   * newest ones get trimmed.
   */
  const problem = (
    health: () => BackupHealth | null,
    off: boolean,
    external?: tauri.ExternalBackupState | null,
  ) => {
    const state = health();
    if (!state) return null;
    const folderProblem = describeFolderProblem(external, t);
    if (folderProblem) return folderProblem;
    // `directory_accessible` is "exists and can be listed, or does not exist yet and can be
    // created", so a journal that has simply never been backed up reports true. False means
    // the journal's own folder is gone, or something has taken the backups path's place.
    if (!state.directory_accessible) return t('prefs.backups.healthUnreachable');
    if (off) return null;
    if (state.last_failure)
      return t('prefs.backups.healthFailed', {
        when: formatInstant(state.last_failure.at),
      });
    if (state.budget_exceeded) return t('prefs.backups.healthBudget');
    return null;
  };

  const actionsDisabled = () => props.reduced === true;

  const changeAutomatic = async (enabled: boolean) => {
    const id = overview()?.journal_id;
    if (!id) return;
    setDeleteOffer(null);
    await run(async (current) => {
      await tauri.setUserBackupsEnabled(id, enabled);
      if (!current()) return;
      await load();
      if (
        current() &&
        !enabled &&
        overview()?.journal_id === id &&
        overview()?.user.snapshots.length
      )
        setDeleteOffer(id);
    });
  };
  const clearUser = async () => {
    const id = deleteOffer();
    if (!id) return;
    const current = capturePanel();
    setPanelBusy(true);
    setDeleteOffer(null);
    try {
      const { failed, folder_unavailable } = await tauri.deleteUserBackups(id);
      if (!current()) return;
      await load();
      if (!current()) return;
      if (folder_unavailable) setError(t('errors.backupFolder.unavailable'));
      else if (failed) setError(t('prefs.backups.deleteFailed'));
    } catch (err) {
      if (!current()) return;
      await load();
      if (current()) setError(mapTauriError(err, t));
    } finally {
      if (current()) setPanelBusy(false);
    }
  };
  const renderStore = (store: tauri.StoreKind) => {
    const safety = store === 'safety';
    const off = () => !safety && overview()?.enabled === false;
    const health = () => overview()?.[store]?.health ?? null;
    const snapshots = (): ListedSnapshot[] => overview()?.[store]?.snapshots ?? [];
    const external = () => overview()?.[store]?.external ?? null;
    const ref = (snapshot: SnapshotMeta): tauri.BackupRef => ({
      journal_key: overview()?.journal_key ?? '',
      store,
      file_name: snapshot.file_name,
    });
    return (
      <section
        class="space-y-3"
        data-testid={safety ? 'backups-section-safety' : 'backups-section-user'}
      >
        <h2 class="text-base font-semibold">
          {safety ? t('prefs.backups.safety') : t('prefs.backups.user')}
        </h2>
        <Show when={safety && snapshots().length > 0}>
          <p class="text-xs text-tertiary">{t('prefs.backups.safetyHint')}</p>
        </Show>
        <Show when={safety}>
          <BackupPlace path={places()?.safety} />
        </Show>
        <Show when={!safety && !props.reduced && overview()?.journal_id}>
          <label class="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              data-testid="backups-auto-toggle"
              checked={!off()}
              // Keep focus while saving. Disabling the focused input sends focus to
              // the body and makes Preferences reclaim it from the Keep dialog.
              aria-disabled={panelBusy() ? 'true' : undefined}
              onInput={(e) => {
                const enabled = e.currentTarget.checked;
                e.currentTarget.checked = !enabled;
                if (!panelBusy()) void changeAutomatic(enabled);
              }}
            />
            {t('prefs.backups.automatic')}
            <span class="text-xs text-secondary">{t('prefs.backups.safetyAlways')}</span>
          </label>
          <Show when={deleteOffer() && deleteOffer() === overview()?.journal_id}>
            <Dialog
              open={true}
              onOpenChange={(open) => {
                if (!open) setDeleteOffer(null);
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
                      if (e.key === 'Escape') {
                        e.stopPropagation();
                        setDeleteOffer(null);
                      }
                    }}
                    class="max-h-full overflow-y-auto max-w-md bg-primary text-primary p-6 rounded-lg shadow-lg space-y-4"
                  >
                    <Dialog.Title class="font-semibold">{t('prefs.backups.off')}</Dialog.Title>
                    <Dialog.Description>
                      {t('prefs.backups.deleteOffer', {
                        count: snapshots().length,
                        safety: snapshots().filter(
                          (s) =>
                            typeof s.trigger === 'object' ||
                            s.trigger === 'pre_restore' ||
                            s.trigger === 'migration',
                        ).length,
                      })}
                      <Show when={snapshots().some((s) => s.trigger === 'adopted')}>
                        {' '}
                        {t('prefs.backups.triggerAdopted')} (
                        {snapshots().filter((s) => s.trigger === 'adopted').length})
                      </Show>
                    </Dialog.Description>
                    <BackupPlace path={places()?.user} />
                    <BackupPlace path={places()?.waiting?.path} />
                    <button
                      type="button"
                      class="interactive-primary rounded-md px-3 py-1"
                      data-testid="backups-keep"
                      onClick={() => setDeleteOffer(null)}
                    >
                      {t('prefs.backups.keep')}
                    </button>
                    <button type="button" class="text-error px-3 py-1" onClick={clearUser}>
                      {t('prefs.backups.deleteAll')}
                    </button>
                  </Dialog.Content>
                </div>
              </Dialog.Portal>
            </Dialog>
          </Show>
        </Show>
        <Show when={!safety && !off()}>
          <div>
            <p class="text-xs text-tertiary leading-relaxed">
              {external() ? t('prefs.backups.folder.hint') : t('prefs.backups.hint')}
            </p>
            <Show when={health()}>
              {(state) => (
                <p class="text-xs text-tertiary leading-relaxed mt-1">
                  {t('prefs.backups.retentionPolicy', {
                    recent: state().recent,
                    dailyDays: state().daily_days,
                    weeklyWeeks: state().weekly_weeks,
                    monthlyMonths: state().monthly_months,
                  })}
                </p>
              )}
            </Show>
          </div>
        </Show>
        {/* Local-only journals (UX-7): the backups are real, but they are not portable. */}
        <Show when={!safety && isAutoProtected()}>
          <div
            class="rounded-md border border-primary bg-tertiary p-3"
            data-testid="backups-local-only-notice"
          >
            <p class="text-sm font-medium text-primary">{t('prefs.backups.localOnlyTitle')}</p>
            <p class="text-xs text-secondary mt-1 leading-relaxed">
              {t('prefs.backups.localOnlyNotice')}
            </p>
          </div>
        </Show>

        <Show when={!safety && (!props.reduced || external()) && overview()?.journal_id}>
          {(journalId) => (
            <BackupFolderSection
              journalId={journalId()}
              external={external()}
              places={places()}
              hasBackups={snapshots().length > 0}
              reduced={props.reduced}
              busy={panelBusy()}
              run={run}
              reload={() => load()}
              onError={setError}
              formatInstant={formatInstant}
            />
          )}
        </Show>

        {/* Health */}
        <div>
          <h3 class="text-sm font-medium text-primary mb-2">{t('prefs.backups.statusTitle')}</h3>
          <Show
            when={
              overview()?.[store]?.error && health()?.directory_accessible !== false
                ? t('prefs.backups.loadError')
                : problem(health, off(), external())
            }
            fallback={
              <Show when={health()}>
                {(state) => (
                  <Show
                    when={!off() && state().newest_created_at}
                    fallback={
                      <p class="text-sm text-secondary" data-testid="backups-health-pending">
                        {off()
                          ? t('prefs.backups.off')
                          : safety
                            ? t('prefs.backups.safetyHint')
                            : t('prefs.backups.pendingFirstBackup')}
                      </p>
                    }
                  >
                    <p class="text-sm text-success" data-testid="backups-health-ok">
                      {t('prefs.backups.healthOk')}
                    </p>
                  </Show>
                )}
              </Show>
            }
          >
            {(message) => (
              <p class="text-sm text-error" role="status" data-testid="backups-health-problem">
                {message()}
              </p>
            )}
          </Show>
          <Show when={health()}>
            {(state) => (
              <div class="text-xs text-tertiary mt-1 space-y-0.5">
                <p>
                  {state().newest_created_at
                    ? t('prefs.backups.lastBackup', {
                        when: formatInstant(state().newest_created_at as string),
                      })
                    : t('prefs.backups.lastBackupNever')}
                </p>
                <p>
                  {t(
                    state().snapshot_count === 1
                      ? 'prefs.backups.countSummary_one'
                      : 'prefs.backups.countSummary_other',
                    { count: state().snapshot_count },
                  )}{' '}
                  {t('prefs.backups.totalSize', {
                    used: formatBytes(state().total_bytes),
                    budget: formatBytes(state().budget_bytes),
                  })}
                </p>
              </div>
            )}
          </Show>
        </div>

        {/* Actions */}
        <div class="flex flex-wrap gap-2">
          <Show when={!safety}>
            <button
              type="button"
              onClick={handleBackUpNow}
              disabled={actionsDisabled() || panelBusy()}
              data-testid="backups-create-button"
              class="px-4 py-2 text-sm font-medium interactive-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
            >
              {busyAction() === 'backup'
                ? t('prefs.backups.backingUp')
                : t('prefs.backups.backUpNow')}
            </button>
          </Show>
          <button
            type="button"
            onClick={() => handleReveal(store)}
            data-testid="backups-reveal-button"
            class="px-4 py-2 text-sm font-medium text-secondary bg-primary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2"
          >
            {t('prefs.backups.revealFolder')}
          </button>
        </div>

        <Show when={actionsDisabled()}>
          <p class="text-xs text-tertiary" data-testid="backups-locked-hint">
            {t('prefs.backups.actionsNeedUnlock')}
          </p>
        </Show>

        {/* List */}
        <Show
          when={!isLoading()}
          fallback={<p class="text-sm text-secondary">{t('prefs.backups.loading')}</p>}
        >
          <Show
            when={snapshots().length > 0}
            fallback={
              <p class="text-sm text-secondary" data-testid="backups-empty">
                {props.reduced || off() || safety
                  ? t('prefs.backups.emptyLocked')
                  : t('prefs.backups.empty')}
              </p>
            }
          >
            <ul class="space-y-2" aria-label={t('prefs.backups.listAria')}>
              <For each={snapshots()}>
                {(snapshot) => (
                  <li class="rounded-md border border-primary p-3" data-testid="backups-list-item">
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                      <span class="text-sm font-medium text-primary">
                        {formatInstant(snapshot.created_at)}
                      </span>
                      <span class="text-xs text-tertiary">{formatAge(snapshot.created_at)}</span>
                    </div>
                    <p class="text-xs text-secondary mt-1">
                      {describeTrigger(snapshot.trigger, t)}
                      <Show when={!props.reduced}>
                        {' · '}
                        {snapshot.entry_count === null
                          ? '—'
                          : t(
                              snapshot.entry_count === 1
                                ? 'prefs.backups.entryCount_one'
                                : 'prefs.backups.entryCount_other',
                              { count: snapshot.entry_count },
                            )}
                      </Show>
                      {' · '}
                      {formatBytes(snapshot.byte_size)}
                    </p>
                    <Show when={!props.reduced && snapshot.entry_date_range}>
                      {(range) => (
                        <p class="text-xs text-tertiary mt-0.5">
                          {t('prefs.backups.dateRange', { from: range()[0], to: range()[1] })}
                        </p>
                      )}
                    </Show>
                    <Show
                      when={
                        !props.reduced && describeRequiredCredential(snapshot.auth_slot_types, t)
                      }
                    >
                      {(hint) => (
                        <p
                          class="text-xs text-tertiary mt-0.5"
                          data-testid="backups-required-credential"
                        >
                          {hint()}
                        </p>
                      )}
                    </Show>
                    <Show when={snapshot.pending || snapshot.damaged}>
                      <p
                        class={
                          snapshot.damaged
                            ? 'text-xs text-error mt-0.5'
                            : 'text-xs text-secondary mt-0.5'
                        }
                        data-testid={
                          snapshot.damaged ? 'backups-item-damaged' : 'backups-item-pending'
                        }
                      >
                        {snapshot.damaged
                          ? t('prefs.backups.folder.rowDamaged')
                          : t('prefs.backups.folder.rowPending')}
                      </p>
                    </Show>
                    <div class="flex flex-wrap items-center gap-2 mt-2">
                      <span
                        class={snapshot.verified ? 'text-xs text-success' : 'text-xs text-tertiary'}
                        title={snapshot.verified ? undefined : t('prefs.backups.unverifiedHint')}
                        data-testid={
                          snapshot.verified ? 'backups-item-verified' : 'backups-item-unverified'
                        }
                      >
                        {snapshot.verified
                          ? t('prefs.backups.verified')
                          : t('prefs.backups.unverified')}
                      </span>
                      <button
                        type="button"
                        onClick={() => handleVerify(ref(snapshot))}
                        disabled={actionsDisabled() || panelBusy()}
                        class="px-2 py-1 text-xs font-medium text-secondary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
                      >
                        {busyAction() === 'verify' &&
                        busyFile()?.store === store &&
                        busyFile()?.file_name === snapshot.file_name
                          ? t('prefs.backups.verifying')
                          : t('prefs.backups.verify')}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleRestore(snapshot, ref(snapshot))}
                        disabled={actionsDisabled() || panelBusy()}
                        data-testid="backups-restore-button"
                        class="px-2 py-1 text-xs font-medium text-secondary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
                      >
                        {busyAction() === 'restore' &&
                        busyFile()?.store === store &&
                        busyFile()?.file_name === snapshot.file_name
                          ? t('prefs.backups.restoring')
                          : t('prefs.backups.restore')}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDelete(ref(snapshot))}
                        disabled={actionsDisabled() || panelBusy()}
                        class="px-2 py-1 text-xs font-medium text-destructive border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
                      >
                        {t('prefs.backups.delete')}
                      </button>
                      {/* Per-entry restore needs a decrypted read of the snapshot, so it is
                        reachable only from the authenticated panel — never reduced/pre-auth
                        mode (Task 4.1 deviation 5: inspection requires an unlocked journal). */}
                      <Show when={!props.reduced}>
                        <button
                          type="button"
                          onClick={() => {
                            if (!panelBusy()) {
                              setInspectRef(ref(snapshot));
                              setInspecting(snapshot);
                            }
                          }}
                          disabled={panelBusy()}
                          data-testid="backups-restore-entries-button"
                          class="px-2 py-1 text-xs font-medium text-secondary border border-primary rounded-md hover:bg-hover focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
                        >
                          {t('prefs.backups.restoreEntriesButton')}
                        </button>
                      </Show>
                    </div>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </Show>
      </section>
    );
  };
  return (
    <div class="space-y-5" data-testid="backups-panel">
      <Show when={error()}>
        <p class="text-sm text-error" role="alert">
          {error()}
        </p>
      </Show>

      <Show when={successMessage()}>
        <p class="text-sm text-success" role="status" data-testid="backups-restore-success">
          {successMessage()}
        </p>
      </Show>

      {renderStore('user')}
      <Show when={overview()?.safety}>{renderStore('safety')}</Show>
      <Show when={inspecting()}>
        {(snapshot) => (
          <BackupInspectDialog
            isOpen={inspecting() !== null}
            reference={inspectRef()!}
            snapshot={snapshot()}
            autoProtected={isAutoProtected()}
            onClose={() => setInspecting(null)}
          />
        )}
      </Show>
    </div>
  );
}
