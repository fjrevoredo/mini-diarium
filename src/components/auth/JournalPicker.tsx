import { createSignal, onSettled, For, Show } from 'solid-js';
import { open, save } from '../../lib/dialog';
import {
  journals,
  activeJournalId,
  switchJournal,
  addJournal,
  renameJournal,
} from '../../state/journals';
import { refreshAuthState, resetAuthTransientState, error as authError } from '../../state/auth';
import { isFlatpak, loadPlatformInfo } from '../../state/platform';
import { checkJournalPath, getDefaultJournalDir } from '../../lib/tauri';
import { mapTauriError } from '../../lib/errors';
import { joinDialogPath, splitDialogPath } from '../../lib/native-path';
import { useI18n } from '../../i18n';
import RecoverJournalForm from './RecoverJournalForm';
import RemoveJournalDialog, { createJournalRemoval } from './RemoveJournalDialog';
import Wordmark from '../brand/Wordmark';

type AddMode = null | 'create' | 'open' | 'recover';

export default function JournalPicker() {
  const t = useI18n();

  const [isWorking, setIsWorking] = createSignal(false);
  const [localError, setLocalError] = createSignal<string | null>(null);
  /** Replaces the shown message, also one that an earlier screen left in the auth state. */
  const showError = (message: string | null) => {
    resetAuthTransientState();
    setLocalError(message);
  };
  const [addMode, setAddMode] = createSignal<AddMode>(null);
  const [newName, setNewName] = createSignal('');
  const [newDir, setNewDir] = createSignal('');
  const [dbFilename, setDbFilename] = createSignal<string | undefined>(undefined);
  // Whether the existence guard just refused the save-dialog result. Non-Flatpak's create form
  // has no inline way to change the filename — only Cancel — so this drives a "Choose a
  // different location…" action that re-opens the save dialog instead of leaving the user stuck.
  const [pathConflict, setPathConflict] = createSignal(false);
  const [recoverSource, setRecoverSource] = createSignal('');
  const [renamingId, setRenamingId] = createSignal<string | null>(null);
  const [renameValue, setRenameValue] = createSignal('');

  onSettled(() => {
    void loadPlatformInfo();
  });

  const handleOpen = async (id: string) => {
    showError(null);
    setIsWorking(true);
    try {
      await switchJournal(id);
      await refreshAuthState();
    } catch (err) {
      showError(mapTauriError(err, t));
    } finally {
      setIsWorking(false);
    }
  };

  const removal = createJournalRemoval({
    setIsWorking,
    setError: showError,
    onRemoved: (notice) => showError(notice ?? null),
  });

  const handleStartRename = (id: string, currentName: string) => {
    setRenamingId(id);
    setRenameValue(currentName);
  };

  const handleFinishRename = async () => {
    const id = renamingId();
    if (!id) return;
    const name = renameValue().trim();
    if (name) {
      try {
        await renameJournal(id, name);
      } catch (err) {
        showError(mapTauriError(err, t));
      }
    }
    setRenamingId(null);
  };

  const handleUseDefaultLocation = async () => {
    showError(null);
    try {
      setNewDir(await getDefaultJournalDir());
    } catch (err) {
      showError(mapTauriError(err, t));
    }
  };

  /** Flatpak-only: overrides the pre-filled default location for the dialog-free create form. */
  const handleBrowseCreateFolder = async () => {
    showError(null);
    const selected = await open({
      directory: true,
      multiple: false,
      title: t('auth.picker.chooseFolderTitle'),
    });
    if (!selected || typeof selected !== 'string') return;
    setNewDir(selected);
  };

  /**
   * Opens the create flow.
   *
   * Non-Flatpak platforms go straight to a native save dialog — the same guarantee Open
   * Existing already gives, so the user always sees and confirms the exact save location.
   * Under Flatpak's zero-`--filesystem=` sandbox that same dialog can hand back a temporary
   * document-portal path instead of a real one (KI-10), so Flatpak shows a dialog-free form
   * with an editable Filename field instead.
   */
  const handleStartCreate = async () => {
    showError(null);
    setPathConflict(false);

    if (isFlatpak()) {
      setAddMode('create');
      if (!dbFilename()) setDbFilename('diary.db');
      if (!newDir()) await handleUseDefaultLocation();
      return;
    }

    let defaultDir: string;
    try {
      defaultDir = await getDefaultJournalDir();
    } catch (err) {
      showError(mapTauriError(err, t));
      return;
    }
    const selected = await save({
      defaultPath: joinDialogPath(defaultDir, 'diary.db'),
      filters: [{ name: 'Database Files', extensions: ['db'] }],
      title: t('auth.picker.createSaveDialogTitle'),
    });
    if (!selected) return;

    const { dir: parentDir, filename: pickedName } = splitDialogPath(selected);
    const filename = pickedName || 'diary.db';
    const stemName = filename.replace(/\.db$/i, '') || 'My Journal';
    setNewDir(parentDir);
    setDbFilename(filename);
    if (!newName()) setNewName(stemName);
    setAddMode('create');
  };

  const handleConfirmCreate = async () => {
    const name = newName().trim();
    const dir = newDir();
    if (!name) {
      showError(t('auth.picker.nameRequired'));
      return;
    }
    // Flatpak's Filename field is free text, so it is normalized here, before the existence
    // check. The backend validates the filename but never rewrites it, so the path checked
    // below and the path registered by addJournal are the same string.
    const filename = isFlatpak() ? dbFilename()?.trim() || 'diary.db' : dbFilename();
    if (isFlatpak()) setDbFilename(filename);
    showError(null);
    setPathConflict(false);
    setIsWorking(true);
    try {
      const exists = await checkJournalPath(joinDialogPath(dir, filename ?? 'diary.db'));
      if (exists) {
        showError(t('auth.picker.alreadyExistsError'));
        setPathConflict(true);
        setIsWorking(false);
        return;
      }
      const journal = await addJournal(name, dir, filename);
      await switchJournal(journal.id);
      await refreshAuthState({ expectNew: true });
    } catch (err) {
      showError(mapTauriError(err, t));
      setIsWorking(false);
    }
  };

  const handleBrowseOpen = async () => {
    showError(null);
    const selected = await open({
      filters: [{ name: 'Database Files', extensions: ['db'] }],
      multiple: false,
      directory: false,
      title: t('auth.picker.selectFolderTitle'),
    });
    if (!selected || typeof selected !== 'string') return;

    const found = await checkJournalPath(selected);
    if (!found) {
      showError(t('auth.picker.noJournalFound'));
      setAddMode('open');
      return;
    }

    const { dir: parentDir, filename: pickedName } = splitDialogPath(selected);
    const filename = pickedName || 'diary.db';
    const stemName = filename.replace(/\.db$/i, '') || 'My Journal';
    setNewDir(parentDir);
    setDbFilename(filename);
    if (!newName()) setNewName(stemName);
    setAddMode('open');
  };

  const handleConfirmOpen = async () => {
    const name = newName().trim();
    const dir = newDir();
    if (!name) {
      showError(t('auth.picker.nameRequired'));
      return;
    }
    showError(null);
    setIsWorking(true);
    try {
      const journal = await addJournal(name, dir, dbFilename());
      await switchJournal(journal.id);
      await refreshAuthState();
    } catch (err) {
      showError(mapTauriError(err, t));
      setIsWorking(false);
    }
  };

  const handleStartRecover = async () => {
    showError(null);
    const selected = await open({
      filters: [{ name: 'Database Files', extensions: ['db'] }],
      multiple: false,
      directory: false,
      title: t('auth.recover.selectFileTitle'),
    });
    if (typeof selected !== 'string') return;
    setRecoverSource(selected);
    setAddMode('recover');
  };

  const cancelAdd = () => {
    setAddMode(null);
    setNewName('');
    setNewDir('');
    setDbFilename(undefined);
    setPathConflict(false);
    showError(null);
  };

  const displayError = () => localError() ?? authError();

  return (
    <div
      data-testid="journal-picker"
      class="min-h-full flex flex-col items-center px-4 py-6 bg-tertiary"
    >
      <div class="my-auto max-w-md w-full">
        <div class="rounded-lg px-8 py-8 shadow-lg bg-primary">
          <RemoveJournalDialog removal={removal} />
          {/* Header */}
          <div class="mb-3 flex justify-center">
            <img src="/logo-transparent.svg" alt="" class="h-16 w-16 rounded-xl" />
          </div>
          <h1 class="mb-6 flex justify-center text-primary">
            <Wordmark class="h-8" label={t('auth.picker.title')} />
          </h1>

          {/* Error banner */}
          <Show when={displayError()}>
            <div role="alert" class="mb-4 rounded-md p-3 bg-error">
              <p class="text-sm text-error">{displayError()}</p>
            </div>
          </Show>

          {/* Journal list */}
          <Show when={journals().length > 0}>
            <h2 class="mb-3 text-sm font-semibold tracking-wide uppercase text-secondary">
              {t('auth.picker.yourJournals')}
            </h2>
            <ul
              aria-label={t('auth.picker.yourJournalsAria')}
              class="mb-6 max-h-96 overflow-y-auto pr-8 -mr-8 space-y-2"
            >
              <For each={journals()}>
                {(journal) => (
                  <li class="border rounded-md p-3 bg-tertiary border-primary">
                    <div class="flex items-start justify-between gap-2">
                      <div class="min-w-0 flex-1">
                        <Show
                          when={renamingId() === journal.id}
                          fallback={
                            <button
                              type="button"
                              class="w-full cursor-pointer rounded text-left text-sm font-medium text-primary hover:text-blue-600 focus:outline-none focus:ring-2 focus:ring-blue-500"
                              title={t('auth.picker.renameAria', { name: journal.name })}
                              aria-label={t('auth.picker.renameAria', { name: journal.name })}
                              onClick={() => handleStartRename(journal.id, journal.name)}
                            >
                              {journal.name}
                              <Show when={activeJournalId() === journal.id}>
                                <span class="btn-active ml-2 inline-block rounded-full px-2 py-0.5 text-xs">
                                  {t('auth.picker.lastUsed')}
                                </span>
                              </Show>
                            </button>
                          }
                        >
                          <input
                            type="text"
                            value={renameValue()}
                            onInput={(e) => setRenameValue(e.currentTarget.value)}
                            onBlur={() => handleFinishRename()}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') void handleFinishRename();
                              if (e.key === 'Escape') setRenamingId(null);
                            }}
                            autofocus
                            class="w-full border rounded px-2 py-1 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
                          />
                        </Show>
                        <p
                          class="mt-1 truncate text-xs font-mono text-tertiary"
                          title={journal.path}
                        >
                          {journal.path}
                        </p>
                      </div>
                      <div class="flex shrink-0 items-center gap-2">
                        <button
                          type="button"
                          data-testid="journal-open-button"
                          onClick={() => handleOpen(journal.id)}
                          disabled={isWorking()}
                          class="interactive-primary rounded-md px-3 py-1.5 text-xs font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500"
                        >
                          {t('auth.picker.openButton')}
                        </button>
                        <button
                          type="button"
                          onClick={() => removal.ask(journal.id)}
                          disabled={isWorking()}
                          class="text-destructive border rounded-md px-3 py-1.5 text-xs font-medium border-primary disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-red-400 hover:bg-hover"
                        >
                          {t('auth.picker.removeButton')}
                        </button>
                      </div>
                    </div>
                  </li>
                )}
              </For>
            </ul>
          </Show>

          {/* Empty state */}
          <Show when={journals().length === 0}>
            <p class="mb-6 text-center text-sm text-secondary">{t('auth.picker.empty')}</p>
          </Show>

          {/* Add Journal section */}
          <div class="border-t pt-5 border-primary">
            <Show when={addMode() === null}>
              <div class="flex gap-3">
                <button
                  type="button"
                  onClick={() => handleStartCreate()}
                  disabled={isWorking()}
                  class="interactive-primary flex-1 rounded-md px-4 py-2.5 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500"
                >
                  {t('auth.picker.createNew')}
                </button>
                <button
                  type="button"
                  onClick={() => handleBrowseOpen()}
                  disabled={isWorking()}
                  class="flex-1 border rounded-md px-4 py-2.5 text-sm font-medium text-secondary border-primary disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500 hover:bg-secondary"
                >
                  {t('auth.picker.openExisting')}
                </button>
              </div>
              <button
                type="button"
                onClick={() => void handleStartRecover()}
                disabled={isWorking()}
                class="mt-3 w-full rounded text-center text-xs underline text-tertiary disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500 hover:text-secondary"
                data-testid="recover-journal-button"
              >
                {t('auth.picker.recoverFromBackup')}
              </button>
            </Show>

            <Show when={addMode() === 'recover'}>
              <RecoverJournalForm source={recoverSource()} onClose={cancelAdd} />
            </Show>

            {/* Create form */}
            <Show when={addMode() === 'create'}>
              <div class="space-y-3">
                <p class="text-xs font-medium text-secondary">{t('auth.picker.createFormTitle')}</p>
                <div>
                  <label class="mb-1 block text-xs font-medium text-secondary">
                    {t('auth.picker.nameLabel')}
                  </label>
                  <input
                    type="text"
                    value={newName()}
                    onInput={(e) => setNewName(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void handleConfirmCreate();
                    }}
                    autofocus
                    class="w-full border rounded-md px-3 py-2 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
                    placeholder={t('auth.picker.namePlaceholder')}
                  />
                </div>

                {/* Flatpak: no native dialog was used, so the filename and location are
                    still editable here (KI-10). */}
                <Show when={isFlatpak()}>
                  <div>
                    <label class="mb-1 block text-xs font-medium text-secondary">
                      {t('auth.picker.filenameLabel')}
                    </label>
                    <input
                      type="text"
                      value={dbFilename() ?? ''}
                      onInput={(e) => setDbFilename(e.currentTarget.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') void handleConfirmCreate();
                      }}
                      class="w-full border rounded-md px-3 py-2 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
                    />
                  </div>
                  <div>
                    <label class="mb-1 block text-xs font-medium text-secondary">
                      {t('auth.picker.locationLabel')}
                    </label>
                    <div class="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => handleBrowseCreateFolder()}
                        class="border rounded-md px-3 py-1.5 text-xs font-medium text-secondary border-primary focus:outline-none hover:bg-hover"
                      >
                        {t('common.browseDotDotDot')}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleUseDefaultLocation()}
                        class="border rounded-md px-3 py-1.5 text-xs font-medium text-secondary border-primary focus:outline-none hover:bg-hover"
                      >
                        {t('auth.picker.useDefaultLocation')}
                      </button>
                      <Show when={newDir()}>
                        <p class="truncate text-xs font-mono text-tertiary" title={newDir()}>
                          {newDir()}
                        </p>
                      </Show>
                    </div>
                    <p class="mt-1 text-xs text-tertiary">{t('auth.picker.defaultLocationHint')}</p>
                  </div>
                </Show>

                {/* Everywhere else: the location was already confirmed in the native save
                    dialog, so this is a read-only reminder, not an editable field. When the
                    existence guard refuses it, this is the only way back to a different one —
                    there is no inline Filename field to edit instead. */}
                <Show when={!isFlatpak() && newDir()}>
                  <p class="mt-1 break-all text-xs font-mono text-tertiary">{newDir()}</p>
                  <Show when={pathConflict()}>
                    <button
                      type="button"
                      onClick={() => {
                        // Clear the auto-filled name too — it was derived from the rejected
                        // file, so keeping it would pair a stale name with the new one.
                        setNewName('');
                        void handleStartCreate();
                      }}
                      class="text-xs underline text-tertiary focus:outline-none hover:text-secondary"
                    >
                      {t('auth.picker.chooseAnotherLocation')}
                    </button>
                  </Show>
                </Show>

                <div class="flex gap-2">
                  <button
                    type="button"
                    onClick={() => handleConfirmCreate()}
                    disabled={isWorking() || !newDir()}
                    class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500"
                  >
                    {isWorking() ? t('auth.picker.creating') : t('common.add')}
                  </button>
                  <button
                    type="button"
                    onClick={cancelAdd}
                    class="border rounded-md px-4 py-2 text-sm font-medium text-secondary border-primary focus:outline-none hover:bg-hover"
                  >
                    {t('common.cancel')}
                  </button>
                </div>
              </div>
            </Show>

            {/* Open existing form */}
            <Show when={addMode() === 'open'}>
              <div class="space-y-3">
                <p class="text-xs font-medium text-secondary">{t('auth.picker.openFormTitle')}</p>
                <div>
                  <button
                    type="button"
                    onClick={() => handleBrowseOpen()}
                    class="border rounded-md px-3 py-1.5 text-xs font-medium text-secondary border-primary focus:outline-none hover:bg-hover"
                  >
                    {t('common.browseDotDotDot')}
                  </button>
                  <Show when={newDir()}>
                    <p class="mt-1 break-all text-xs font-mono text-tertiary">{newDir()}</p>
                  </Show>
                </div>
                <Show when={newDir()}>
                  <div>
                    <label class="mb-1 block text-xs font-medium text-secondary">
                      {t('auth.picker.nameLabel')}
                    </label>
                    <input
                      type="text"
                      value={newName()}
                      onInput={(e) => setNewName(e.currentTarget.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') void handleConfirmOpen();
                      }}
                      autofocus
                      class="w-full border rounded-md px-3 py-2 text-sm bg-primary text-primary border-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
                      placeholder={t('auth.picker.journalNamePlaceholder')}
                    />
                  </div>
                  <div class="flex gap-2">
                    <button
                      type="button"
                      onClick={() => handleConfirmOpen()}
                      disabled={isWorking()}
                      class="interactive-primary rounded-md px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500"
                    >
                      {isWorking() ? t('auth.picker.opening') : t('common.open')}
                    </button>
                    <button
                      type="button"
                      onClick={cancelAdd}
                      class="border rounded-md px-4 py-2 text-sm font-medium text-secondary border-primary focus:outline-none hover:bg-hover"
                    >
                      {t('common.cancel')}
                    </button>
                  </div>
                </Show>
                <Show when={!newDir()}>
                  <button
                    type="button"
                    onClick={cancelAdd}
                    class="text-xs underline text-tertiary focus:outline-none hover:text-secondary"
                  >
                    {t('common.cancel')}
                  </button>
                </Show>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </div>
  );
}
