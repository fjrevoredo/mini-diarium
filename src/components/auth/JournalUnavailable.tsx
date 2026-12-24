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
      class="flex flex-col min-h-full items-center bg-tertiary px-4 py-6"
    >
      <div class="my-auto w-full max-w-md">
        <div class="rounded-lg bg-primary px-8 py-8 shadow-lg space-y-5">
          <RemoveJournalDialog removal={removal} />
          <div class="flex justify-center">
            <img src="/logo-transparent.svg" alt="" class="h-16 w-16 rounded-xl" />
          </div>
          <h1 class="text-center text-2xl font-bold text-primary">
            {props.missing
              ? t('auth.unavailable.missingTitle')
              : t('auth.unavailable.unreachableTitle')}
          </h1>

          <div class="rounded-md border border-primary bg-tertiary p-3">
            <p class="text-sm font-medium text-primary break-words">{journal()?.name}</p>
            <p class="mt-1 text-xs text-tertiary font-mono break-all select-all">{path()}</p>
          </div>

          <p class="text-sm text-secondary">
            {props.missing
              ? t('auth.unavailable.missingMessage')
              : t('auth.unavailable.unreachableMessage')}
          </p>
          <ul class="list-disc space-y-1 pl-5 text-sm text-secondary">
            <li>{t('auth.unavailable.stepDrive')}</li>
            <li>
              {localOnly() ? t('auth.unavailable.stepLocalOnly') : t('auth.unavailable.stepMoved')}
            </li>
          </ul>

          <Show when={error()}>
            <div role="alert" class="rounded-md bg-error p-3">
              <p class="text-sm text-error">{error()}</p>
            </div>
          </Show>

          <div class="space-y-3">
            <button
              type="button"
              onClick={() => goToJournalPicker()}
              disabled={isWorking()}
              class="w-full rounded-md interactive-primary px-4 py-2.5 text-sm font-medium focus:outline-none focus:ring-2 focus:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed"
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
              class="w-full rounded-md border border-primary px-4 py-2.5 text-sm font-medium text-destructive hover:bg-hover focus:outline-none focus:ring-2 focus:ring-red-400 disabled:opacity-50 disabled:cursor-not-allowed"
            >
              {t('auth.unavailable.removeFromList')}
            </button>
          </div>

          <Show when={props.missing && !localOnly()}>
            <div class="border-t border-primary pt-4 text-center">
              <button
                type="button"
                data-testid="journal-missing-create-button"
                onClick={() => createJournalHere()}
                disabled={isWorking()}
                class="text-sm text-secondary underline hover:text-primary focus:outline-none focus:ring-2 focus:ring-blue-500 rounded disabled:opacity-50 disabled:cursor-not-allowed"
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
