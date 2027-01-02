import { createSignal, createEffect, Show } from 'solid-js';
import { confirm as dialogConfirm, open as openDirDialog } from '../../../lib/dialog';
import { createLogger } from '../../../lib/logger';
import * as tauri from '../../../lib/tauri';
import { mapTauriError } from '../../../lib/errors';
import { useI18n } from '../../../i18n';
import { cancelJobForTransition } from '../../../state/jobs';
import { editorSession } from '../../../state/editorSession';
import { activeJournalId } from '../../../state/journals';
import type { TabProps } from './shared';

const log = createLogger('Preferences');

export default function PreferencesDataTab(props: TabProps) {
  const t = useI18n();

  const [journalPath, setJournalPath] = createSignal<string>('');
  const [changeDirError, setChangeDirError] = createSignal<string | null>(null);
  const [isChangingDir, setIsChangingDir] = createSignal(false);

  // Load (and reload on overlay re-open) the journal path
  createEffect(props.isOpen, (isOpen) => {
    if (isOpen) {
      setChangeDirError(null);
      setIsChangingDir(false);
      tauri
        .getJournalPath()
        .then(setJournalPath)
        .catch((err) => log.error('Failed to load journal path:', err));
    }
  });

  const handleResetJournal = async () => {
    // Capture the confirmed journal identity before opening confirmation dialogs.
    const confirmedSession = editorSession();
    if (!confirmedSession) return;
    const confirmedJournalId = activeJournalId();
    const confirmedDbPath = journalPath() || (await tauri.getJournalPath().catch(() => null));

    const confirmed = await dialogConfirm(t('prefs.data.resetConfirmMessage'), {
      title: t('prefs.data.resetConfirmTitle'),
      kind: 'warning',
    });
    if (!confirmed) return;

    const doubleConfirmed = await dialogConfirm(t('prefs.data.resetDoubleConfirmMessage'), {
      title: t('prefs.data.resetDoubleConfirmTitle'),
      kind: 'warning',
    });
    if (!doubleConfirmed) return;

    if (editorSession() !== confirmedSession || activeJournalId() !== confirmedJournalId) {
      return;
    }

    try {
      cancelJobForTransition();
      await tauri.resetJournal(confirmedSession, confirmedJournalId, confirmedDbPath);
      // The journal will be locked and reset, which will trigger the auth state to change
      window.location.reload();
    } catch (err) {
      const message = mapTauriError(err, t);
      alert(t('prefs.data.resetFailedAlert', { message }));
    }
  };

  const handleChangeJournalDirectory = async () => {
    setChangeDirError(null);
    // Capture confirmed journal identity BEFORE opening the folder chooser or backup dialog.
    const confirmedSession = editorSession();
    const confirmedJournalId = activeJournalId();
    const confirmedDbPath = journalPath() || (await tauri.getJournalPath().catch(() => null));

    const selected = await openDirDialog({
      directory: true,
      multiple: false,
      title: t('prefs.data.changeDirectoryTitle'),
    });
    if (!selected || typeof selected !== 'string') return;

    const oldPath = confirmedDbPath ?? '';
    let hadBackups = false;
    let moveBackups = false;
    try {
      // Backups in a folder that the user selected do not move with the journal.
      const inSelectedFolder = (await tauri.getBackupOverview()).user.external;
      hadBackups = !inSelectedFolder && (await tauri.listBackups()).length > 0;
      if (hadBackups) {
        moveBackups = await dialogConfirm(t('prefs.data.moveBackupsConfirmMessage'), {
          title: t('prefs.data.moveBackupsConfirmTitle'),
        });
      }
    } catch (err) {
      // Not fatal to the move itself — worst case the user is not offered the choice and
      // the history stays behind, which is what already happened before this feature existed.
      log.error('Failed to check for existing backups before moving the journal:', err);
    }

    if (editorSession() !== confirmedSession || activeJournalId() !== confirmedJournalId) {
      return;
    }

    setIsChangingDir(true);
    try {
      cancelJobForTransition();
      await tauri.changeJournalDirectory(
        selected,
        moveBackups,
        confirmedSession,
        confirmedJournalId,
        confirmedDbPath,
      );
      if (hadBackups && !moveBackups) {
        // `journalPath()` can still be empty if its own load failed silently (see the
        // createEffect above) — fall back rather than showing a message that trails off
        // after the colon.
        alert(
          t('prefs.data.backupsStayedAlert', {
            path: oldPath || t('prefs.data.previousLocationFallback'),
          }),
        );
      }
      window.location.reload();
    } catch (err) {
      setChangeDirError(mapTauriError(err, t));
    } finally {
      setIsChangingDir(false);
    }
  };

  return (
    <div
      id="pref-panel-data"
      role="tabpanel"
      aria-labelledby="pref-tab-data"
      tabindex={0}
      class="space-y-6 focus:outline-none"
    >
      {/* Current Path */}
      <div>
        <label class="mb-2 block text-sm font-medium text-secondary">
          {t('prefs.data.currentLocationLabel')}
        </label>
        <div class="break-all border rounded-md px-3 py-3 text-sm font-mono bg-tertiary text-secondary border-primary">
          {journalPath() || t('layout.loading')}
        </div>
      </div>

      {/* Change Location */}
      <div class="space-y-2">
        <button
          type="button"
          onClick={handleChangeJournalDirectory}
          disabled={isChangingDir()}
          class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500"
        >
          {isChangingDir() ? t('prefs.data.moving') : t('prefs.data.changeLocation')}
        </button>
        <Show when={changeDirError()}>
          <p class="text-sm text-error">{changeDirError()}</p>
        </Show>
        <p class="text-xs text-tertiary">{t('prefs.data.changeLocationHint')}</p>
      </div>

      {/* Reset Journal */}
      <div class="mt-2 border-t pt-4 border-primary space-y-2">
        <button
          type="button"
          onClick={handleResetJournal}
          class="interactive-destructive rounded-md px-4 py-2 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-red-500"
        >
          {t('prefs.data.resetJournal')}
        </button>
        <p class="text-xs leading-relaxed text-tertiary">{t('prefs.data.resetJournalHint')}</p>
      </div>
    </div>
  );
}
