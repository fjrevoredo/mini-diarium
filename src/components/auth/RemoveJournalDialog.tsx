import { createSignal, Show } from 'solid-js';
import { Dialog } from '../ui/Dialog';
import { journals, removeJournal } from '../../state/journals';
import { getBackupPlaces, type BackupPlaces } from '../../lib/tauri';
import { mapTauriError } from '../../lib/errors';
import { useI18n } from '../../i18n';
import BackupPlace from '../backups/BackupPlace';

/**
 * State of the removal of a journal from the list. Every screen that offers the removal uses
 * it, so that no path skips the consent for the local key or for backups that exist only on
 * this device.
 */
export function createJournalRemoval(opts: {
  setIsWorking: (working: boolean) => void;
  setError: (message: string | null) => void;
  /** `notice` is set when the journal is removed, but some of its backups are not. */
  onRemoved: (notice?: string) => void;
}) {
  const t = useI18n();
  const [removing, setRemoving] = createSignal<string | null>(null);
  const [deleteSafety, setDeleteSafety] = createSignal(false);
  // Backups that exist only on this device. The removal deletes them, so it needs a consent.
  const [places, setPlaces] = createSignal<BackupPlaces | null>(null);
  const waiting = () => places()?.waiting?.count ?? 0;
  const [waitingConfirmed, setWaitingConfirmed] = createSignal(false);
  // The list entry holds the local key, and the removal deletes it. The journal can also have a
  // password or a key file, but the list does not know that, so each local key needs a consent.
  const hasLocalKey = () => journals().find((j) => j.id === removing())?.auto_protected === true;
  const [keyLossConfirmed, setKeyLossConfirmed] = createSignal(false);
  const canRemove = () =>
    (waiting() === 0 || waitingConfirmed()) && (!hasLocalKey() || keyLossConfirmed());

  const run = async (action: () => Promise<void>) => {
    opts.setError(null);
    opts.setIsWorking(true);
    try {
      await action();
    } catch (err) {
      opts.setError(mapTauriError(err, t));
    } finally {
      opts.setIsWorking(false);
    }
  };

  const ask = (id: string) =>
    run(async () => {
      const found = await getBackupPlaces(id);
      setDeleteSafety(false);
      setWaitingConfirmed(false);
      setKeyLossConfirmed(false);
      setPlaces(found);
      setRemoving(id);
    });

  const confirm = async () => {
    const id = removing();
    if (!id || !canRemove()) return;
    const destroy = deleteSafety();
    const confirmed = waiting();
    setRemoving(null);
    await run(async () => {
      const incomplete = await removeJournal(id, destroy, confirmed);
      opts.onRemoved(incomplete ? t('prefs.backups.deleteFailed') : undefined);
    });
  };

  return {
    removing,
    deleteSafety,
    setDeleteSafety,
    places,
    waiting,
    waitingConfirmed,
    setWaitingConfirmed,
    hasLocalKey,
    keyLossConfirmed,
    setKeyLossConfirmed,
    canRemove,
    ask,
    confirm,
    cancel: () => setRemoving(null),
  };
}

export default function RemoveJournalDialog(props: {
  removal: ReturnType<typeof createJournalRemoval>;
}) {
  const t = useI18n();
  return (
    <Dialog
      open={props.removal.removing() !== null}
      onOpenChange={(open) => {
        if (!open) props.removal.cancel();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center">
          <Dialog.Content class="max-h-full overflow-y-auto max-w-md bg-primary text-primary p-6 rounded-lg shadow-lg space-y-4">
            <Dialog.Title class="font-semibold">{t('auth.picker.confirmRemoveTitle')}</Dialog.Title>
            <Dialog.Description>{t('auth.picker.confirmRemoveMessage')}</Dialog.Description>
            <Show when={props.removal.hasLocalKey()}>
              <div role="alert" class="rounded-md bg-error p-3 space-y-2 text-sm text-error">
                <p>{t('auth.picker.localKeyLoss')}</p>
                <label class="flex items-center gap-2 font-medium">
                  <input
                    type="checkbox"
                    checked={props.removal.keyLossConfirmed()}
                    onInput={(e) => props.removal.setKeyLossConfirmed(e.currentTarget.checked)}
                  />
                  {t('auth.picker.confirmLocalKeyLoss')}
                </label>
              </div>
            </Show>
            <Show when={props.removal.places()?.user}>
              <div class="space-y-1 text-sm">
                <p>{t('auth.picker.userBackupsStay')}</p>
                <BackupPlace path={props.removal.places()?.user} />
              </div>
            </Show>
            <label class="flex items-center gap-2">
              <input
                type="checkbox"
                checked={props.removal.deleteSafety()}
                onInput={(e) => props.removal.setDeleteSafety(e.currentTarget.checked)}
              />
              {t('prefs.backups.deleteSafety')}
            </label>
            <BackupPlace path={props.removal.places()?.safety} />
            <Show when={props.removal.waiting() > 0}>
              <div role="alert" class="rounded-md bg-error p-3 space-y-2 text-sm text-error">
                <p>{t('auth.picker.waitingBackups', { count: props.removal.waiting() })}</p>
                <BackupPlace path={props.removal.places()?.waiting?.path} />
                <label class="flex items-center gap-2 font-medium">
                  <input
                    type="checkbox"
                    checked={props.removal.waitingConfirmed()}
                    onInput={(e) => props.removal.setWaitingConfirmed(e.currentTarget.checked)}
                  />
                  {t('auth.picker.confirmWaitingBackups')}
                </label>
              </div>
            </Show>
            <div class="flex justify-end gap-3">
              <button type="button" class="px-3 py-2" onClick={() => props.removal.cancel()}>
                {t('common.cancel')}
              </button>
              <button
                type="button"
                class="text-error px-3 py-2 disabled:opacity-50 disabled:cursor-not-allowed"
                disabled={!props.removal.canRemove()}
                onClick={() => void props.removal.confirm()}
              >
                {t('auth.picker.removeButton')}
              </button>
            </div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
