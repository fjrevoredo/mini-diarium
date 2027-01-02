import { createSignal, onSettled, Show } from 'solid-js';
import { useI18n } from '../../i18n';
import { getJournalPath } from '../../lib/tauri';
import { createJournalHere, goToJournalPicker } from '../../state/auth';
import { activeJournalId, journals } from '../../state/journals';
import RemoveJournalDialog, { createJournalRemoval } from './RemoveJournalDialog';

/** Shown for a saved journal whose file is missing, or whose location cannot be read. */
export default function JournalUnavailable(props: { missing: boolean }) {
  const t = useI18n();
  const [path, setPath] = createSignal('');
  const [isWorking, setIsWorking] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const journal = () => journals().find((j) => j.id === activeJournalId());
  // The list entry of a local-only journal holds its only key. A removal, or a new journal in
  // its place, makes the old file impossible to open.
  const localOnly = () => journal()?.auto_protected === true;
  const removal = createJournalRemoval({ setIsWorking, setError, onRemoved: goToJournalPicker });

  onSettled(() => {
    // The path only helps the user to find the file, so the screen works without it.
    void getJournalPath().then(setPath, () => undefined);
  });

  return (
    <div
      data-testid="journal-unavailable-screen"
      class="min-h-full flex flex-col items-center px-4 py-6 bg-tertiary"
    >
      <div class="my-auto max-w-md w-full">
        <div class="rounded-lg px-8 py-8 shadow-lg bg-primary space-y-5">
          <RemoveJournalDialog removal={removal} />
          <div class="flex justify-center">
            <img src="/logo-transparent.svg" alt="" class="h-16 w-16 rounded-xl" />
          </div>
          <h1 class="text-center text-2xl font-bold text-primary">
            {props.missing
              ? t('auth.unavailable.missingTitle')
              : t('auth.unavailable.unreachableTitle')}
          </h1>

          <div class="border rounded-md p-3 bg-tertiary border-primary">
            <p class="break-words text-sm font-medium text-primary">{journal()?.name}</p>
            <p class="mt-1 select-all break-all text-xs font-mono text-tertiary">{path()}</p>
          </div>

          <p class="text-sm text-secondary">
            {props.missing
              ? t('auth.unavailable.missingMessage')
              : t('auth.unavailable.unreachableMessage')}
          </p>
          <ul class="list-disc pl-5 text-sm text-secondary space-y-1">
            <li>{t('auth.unavailable.stepDrive')}</li>
            <li>
              {localOnly() ? t('auth.unavailable.stepLocalOnly') : t('auth.unavailable.stepMoved')}
            </li>
          </ul>

          <Show when={error()}>
            <div role="alert" class="rounded-md p-3 bg-error">
              <p class="text-sm text-error">{error()}</p>
            </div>
          </Show>

          <div class="space-y-3">
            <button
              type="button"
              onClick={() => goToJournalPicker()}
              disabled={isWorking()}
              class="interactive-primary w-full rounded-md px-4 py-2.5 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500"
            >
              {t('auth.prompt.backToJournals')}
            </button>
            <button
              type="button"
              onClick={() => {
                const id = activeJournalId();
                if (id) void removal.ask(id);
              }}
              disabled={isWorking()}
              class="text-destructive w-full border rounded-md px-4 py-2.5 text-sm font-medium border-primary disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-red-400 hover:bg-hover"
            >
              {t('auth.unavailable.removeFromList')}
            </button>
          </div>

          <Show when={props.missing && !localOnly()}>
            <div class="border-t pt-4 text-center border-primary">
              <button
                type="button"
                data-testid="journal-missing-create-button"
                onClick={() => createJournalHere()}
                disabled={isWorking()}
                class="rounded text-sm underline text-secondary disabled:cursor-not-allowed disabled:opacity-50 focus:outline-none focus:ring-2 focus:ring-blue-500 hover:text-primary"
              >
                {t('auth.unavailable.createHere')}
              </button>
              <p class="mt-1 text-xs text-tertiary">{t('auth.unavailable.createHereHint')}</p>
            </div>
          </Show>
        </div>
      </div>
    </div>
  );
}
