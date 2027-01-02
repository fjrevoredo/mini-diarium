import { saveNotice, serialized } from './editor-panel/saveQueue';
import { captureEditorSession, editorDraining, editorSession } from '../../state/editorSession';
import { isInputFrozen } from '../../lib/input-freeze';
import { createSignal, createEffect, onSettled, Show, untrack } from 'solid-js';
import { Editor } from '@tiptap/core';
import { createLogger } from '../../lib/logger';
import { useI18n } from '../../i18n';
import TitleEditor from '../editor/TitleEditor';
import DiaryEditor from '../editor/DiaryEditor';
import WordCount from '../editor/WordCount';
import { EntryNavBar } from '../editor/EntryNavBar';
import { selectedDate, selectedEntryId, setSelectedEntryId } from '../../state/ui';
import { readTextFile, setEntryLocked } from '../../lib/tauri';
import EntryTags from '../editor/EntryTags';
import EntryAttachments from '../editor/EntryAttachments';
import { entryAttachments } from '../../state/entryAttachments';
import type { DiaryEntry, EntryMetadata } from '../../lib/tauri';
import { formatTimestamp } from '../../lib/dates';
import { isSaving, refreshLockedDates } from '../../state/entries';
import { preferences } from '../../state/preferences';
import { open as openDialog } from '../../lib/dialog';
import { appendHtml } from '../../lib/append-html';
import { parseMarkdownToHtml } from '../../lib/markdown';
import { sanitizeEntryHtml } from '../../lib/sanitize-html';
import { mapTauriError } from '../../lib/errors';
import { countWordsInHtml, countWordsFromText } from '../../lib/wordcount';
import { useEditorEmptyCheck, computeIsEmpty } from './editor-panel/useEditorEmptyCheck';
import { useEntryLifecycle } from './editor-panel/useEntryLifecycle';
import { useMultiEntryNav } from './editor-panel/useMultiEntryNav';
import { focusEditorEnd, onFirstUserInput } from './editor-panel/initialEditorFocus';
import { hasFocusedEditorOnUnlock, setHasFocusedEditorOnUnlock } from '../../state/session';

const log = createLogger('Editor');

export default function EditorPanel(props: { entryHost?: HTMLDivElement } = {}) {
  const session = captureEditorSession();
  const t = useI18n();
  const [title, setTitle] = createSignal('');
  const [content, setContent] = createSignal('');
  const [wordCount, setWordCount] = createSignal(0);
  const [editorInstance, setEditorInstance] = createSignal<Editor | null>(null);

  // Multi-entry state (shared between lifecycle + nav hooks).
  const [dayEntries, setDayEntries] = createSignal<DiaryEntry[]>([]);
  const [currentIndex, setCurrentIndex] = createSignal(0);
  const [pendingEntryId, setPendingEntryId] = createSignal<number | null>(null);
  const [isCreatingEntry, setIsCreatingEntry] = createSignal(false);

  const [importError, setImportError] = createSignal<string | null>(null);
  const [entryMetadata, setEntryMetadata] = createSignal<EntryMetadata | null>(null);
  const [documentGeneration, setDocumentGeneration] = createSignal(0);
  const bumpDocumentGeneration = () => setDocumentGeneration((g) => g + 1);

  const emptyCheck = useEditorEmptyCheck({ editorInstance, content });

  const lifecycle = useEntryLifecycle({
    t,
    selectedDate,
    editorInstance,
    title,
    setTitle,
    content,
    setContent,
    setWordCount,
    dayEntries,
    setDayEntries,
    currentIndex,
    setCurrentIndex,
    pendingEntryId,
    setPendingEntryId,
    isCreatingEntry,
    setIsCreatingEntry,
    emptyCheck,
    entryMetadata,
    setEntryMetadata,
    bumpDocumentGeneration,
  });

  // Only read-side state + the lifecycle hook: the entry-switch setters are reached
  // exclusively through lifecycle.entryCommitTargets so the commit stays atomic.
  const nav = useMultiEntryNav({
    t,
    selectedDate,
    dayEntries,
    setDayEntries,
    currentIndex,
    pendingEntryId,
    isCreatingEntry,
    setIsCreatingEntry,
    emptyCheck,
    lifecycle,
  });

  // Keep the old document read-only through the refetch and HTML resolution.
  const [moves, setMoves] = createSignal(0);
  const move = async (operation: Promise<void>) => {
    setMoves((n) => n + 1);
    try {
      await operation;
    } finally {
      setMoves((n) => n - 1);
    }
  };

  createEffect(selectedDate, (date) => {
    void lifecycle.loadEntriesForDate(date);
  });

  // Same-day deep-link from search: when the target entry is on the already-open date the
  // date effect above doesn't re-fire (selectedDate is unchanged), so navigate within the
  // current day here. Cross-date targets are consumed by loadEntriesForDate when the new
  // day loads; for those this no-ops (the id isn't in the current day's entries) and then
  // clears when that load nulls the signal. dayEntries is read untracked so only a change
  // to selectedEntryId drives this effect.
  createEffect(selectedEntryId, (targetId) => {
    if (targetId === null) return;
    const idx = untrack(() => dayEntries().findIndex((e) => e.id === targetId));
    if (idx >= 0) {
      setSelectedEntryId(null);
      void move(nav.navigateToEntry(idx));
    }
  });

  // Auto-focus the editor once after unlock so the user can start typing immediately.
  // resetSessionState() resets hasFocusedEditorOnUnlock on lock, so this runs again on the next
  // unlock. The first key or pointer press ends it: from then on the user decides where focus is,
  // and the animation frame can run much later than that press on a busy machine.
  createEffect(
    () => ({
      ed: editorInstance(),
      loading: lifecycle.isLoadInFlight(),
      focused: hasFocusedEditorOnUnlock(),
    }),
    ({ ed, loading, focused }) => {
      if (focused) return;
      const stopListening = onFirstUserInput(() => setHasFocusedEditorOnUnlock(true));
      // Do not invite typing into an editor whose entry has not finished loading: the load
      // is about to replace the document, and a keystroke that lands first races the
      // id/title/content commit. Re-runs when the load settles. See TODO-0089.
      if (loading || !ed || ed.isDestroyed) return stopListening;
      const frame = requestAnimationFrame(() => {
        // The editor can be destroyed, or the user can press a key, between scheduling and this
        // frame. A destroyed editor has no view, so any use of it would throw.
        if (ed.isDestroyed || editorInstance() !== ed || hasFocusedEditorOnUnlock()) return;
        focusEditorEnd(ed);
        setHasFocusedEditorOnUnlock(true);
      });
      return () => {
        stopListening();
        cancelAnimationFrame(frame);
      };
    },
  );

  const handleContentUpdate = (newContent: string) => {
    setContent(newContent);
    // Update the reactive trigger so isContentEmpty() re-evaluates with TipTap's actual
    // document state. Fires after TipTap processes the content, not when the SolidJS
    // content() signal is set — closes the timing gap where editor.isEmpty is stale.
    const edInst = editorInstance();
    // One emptiness verdict, computed once and carried with the payload — the debounced
    // save must not re-derive it 500 ms later from state that has since moved on.
    const isEmpty = computeIsEmpty(edInst, newContent);
    emptyCheck.setEditorIsEmpty(isEmpty);
    setWordCount(
      edInst && !edInst.isDestroyed
        ? countWordsFromText(edInst.getText())
        : countWordsInHtml(newContent),
    );
    const id = pendingEntryId();
    if (id !== null) {
      lifecycle.debouncedSave(id, title(), newContent, isEmpty, entryMetadata());
    } else {
      // Skip creation on programmatic updates (loading an empty day fires onUpdate with empty content).
      if (isEmpty) return;
      log.debug('handleContentUpdate: pendingEntryId=null, first real content keystroke');
      lifecycle.startEntryCreation('handleContentUpdate');
    }
  };

  const handleTitleInput = (newTitle: string) => {
    setTitle(newTitle);
    const id = pendingEntryId();
    if (id !== null) {
      lifecycle.debouncedSave(
        id,
        newTitle,
        content(),
        computeIsEmpty(editorInstance(), content()),
        entryMetadata(),
      );
    } else {
      if (newTitle.trim() === '') return;
      // Length only, never the text — the title is entry content. Matches the convention
      // in useEntryPersistence.ts.
      log.debug(`handleTitleInput: pendingEntryId=null, titleLen=${newTitle.length}`);
      lifecycle.startEntryCreation('handleTitleInput');
    }
  };

  const handleTitleEnter = () => {
    const editor = editorInstance();
    if (editor && !editor.isDestroyed) {
      editor.commands.focus('end');
    }
  };

  // Whether the currently displayed entry is locked (read-only). Drives the editor,
  // title input, delete button, and lock toggle. See TODO-0071.
  const currentLocked = () => dayEntries()[currentIndex()]?.locked ?? false;

  // Blank for the "+" button: no text and no attachments (TODO-0114).
  const isEntryBlank = () => emptyCheck.isContentEmpty() && entryAttachments().length === 0;

  const handleToggleLock = async () => {
    const id = pendingEntryId();
    if (id === null) return;
    const next = !currentLocked();
    try {
      if (next) {
        // Ask before silently erasing real content (TODO-0104).
        if (!(await lifecycle.canLeaveCurrentEntry('toggleLock'))) return;
        // A confirmed delete inside the guard removes this exact entry and clears the
        // editor (pendingEntryId -> null) — there is nothing left to lock. Bail rather
        // than calling setEntryLocked on a now-deleted id.
        if (pendingEntryId() !== id) return;
      }
      if (lifecycle.isDisposed()) return;
      await serialized(session, () => setEntryLocked(session, id, next));
      if (lifecycle.isDisposed()) return;
      // Update the local entry so currentLocked() flips and the editor becomes read-only
      // (or editable) immediately, without a full reload.
      setDayEntries((prev) => prev.map((e) => (e.id === id ? { ...e, locked: next } : e)));
      // Refresh the calendar + timeline indicators.
      await refreshLockedDates();
    } catch (err) {
      setImportError(mapTauriError(err, t));
    }
  };

  const handleImportMarkdown = async () => {
    setImportError(null);

    const targetGeneration = documentGeneration();
    const isStillCurrent = () =>
      !lifecycle.isDisposed() &&
      !editorDraining() &&
      !isInputFrozen() &&
      editorSession() === session &&
      documentGeneration() === targetGeneration &&
      !currentLocked();

    const initialEditor = editorInstance();
    if (!initialEditor || initialEditor.isDestroyed || !isStillCurrent()) {
      setImportError(t('editor.importMarkdownNoEditor'));
      return;
    }

    let filePath: string | null;
    try {
      filePath = (await openDialog({
        multiple: false,
        filters: [{ name: 'Markdown', extensions: ['md'] }],
      })) as string | null;
    } catch (err) {
      if (isStillCurrent()) log.error('Failed to open file dialog:', err);
      return;
    }
    if (!filePath || !isStillCurrent()) return; // user cancelled or navigated/locked

    let markdown: string;
    try {
      markdown = await readTextFile(filePath);
    } catch (err) {
      if (!isStillCurrent()) return;
      log.error('Failed to read markdown file:', err);
      setImportError(mapTauriError(err, t));
      return;
    }

    const editor = editorInstance();
    if (!isStillCurrent() || !editor || editor.isDestroyed || editor.isEditable === false) return;

    const html = sanitizeEntryHtml(parseMarkdownToHtml(markdown));

    if (emptyCheck.isContentEmpty()) {
      // Empty entry: replace content — triggers onUpdate → handleContentUpdate →
      // auto-creates entry if needed, then queues debouncedSave.
      editor.commands.setContent(html, { emitUpdate: true });
    } else {
      // Non-empty entry: add the blocks at the end. The user adds a separator if they want one.
      appendHtml(editor, html);
    }
  };

  // The native close handshake owns saving. Unload cannot await an IPC write.
  onSettled(() => () => lifecycle.dispose());

  return (
    <div
      class="writing-panel h-full flex flex-col bg-primary"
      inert={moves() > 0 || lifecycle.isLoadInFlight()}
    >
      <EntryNavBar
        host={props.entryHost}
        entries={dayEntries()}
        activeTitle={title()}
        activeText={content()}
        busy={editorDraining() || moves() > 0 || lifecycle.isLoadInFlight()}
        date={new Date(selectedDate() + 'T00:00:00').toLocaleDateString(preferences().language, {
          weekday: 'short',
          month: 'short',
          day: 'numeric',
        })}
        previews={preferences().showTimelinePreview}
        hideTitles={preferences().hideTitles}
        total={dayEntries().length}
        index={currentIndex()}
        onPrev={() => void move(nav.navigateToEntry(currentIndex() - 1))}
        onNext={() => void move(nav.navigateToEntry(currentIndex() + 1))}
        onGoTo={(idx) => void move(nav.navigateToEntry(idx))}
        onAdd={() => void move(nav.addEntry())}
        addDisabled={isCreatingEntry() || pendingEntryId() === null || isEntryBlank()}
        addTitle={
          isCreatingEntry()
            ? t('editor.addEntryCreating')
            : pendingEntryId() === null || isEntryBlank()
              ? t('editor.addEntryHint')
              : t('editor.addEntryTitle')
        }
        onDelete={() => void move(nav.handleDeleteEntry())}
        deleteDisabled={isCreatingEntry() || dayEntries().length <= 1 || currentLocked()}
        deleteTitle={t('editor.deleteEntry')}
        onToggleLock={() => void move(handleToggleLock())}
        locked={currentLocked()}
        lockDisabled={isCreatingEntry() || pendingEntryId() === null}
        lockTitle={currentLocked() ? t('editor.unlockEntry') : t('editor.lockEntry')}
      />
      <div class="flex-1 overflow-y-auto px-6 pb-6">
        <div class="mx-auto max-w-3xl min-h-full w-full flex flex-col pt-4">
          <div class="writing-column flex-1 space-y-4">
            <Show when={!preferences().hideTitles}>
              <TitleEditor
                value={title()}
                onInput={handleTitleInput}
                onEnter={handleTitleEnter}
                placeholder={t('editor.titleOptionalPlaceholder')}
                spellCheck={preferences().enableSpellcheck}
                readOnly={currentLocked()}
              />
              <Show when={preferences().showEntryTimestamps}>
                <Show when={dayEntries()[currentIndex()]}>
                  {(entry) => (
                    <div class="flex flex-wrap gap-x-4 gap-y-0.5">
                      <p class="text-xs text-tertiary">
                        {t('editor.timestampCreated', {
                          timestamp: formatTimestamp(entry().date_created, preferences().language),
                        })}
                      </p>
                      <Show when={entry().date_updated !== entry().date_created}>
                        <p class="text-xs text-tertiary">
                          {t('editor.timestampUpdated', {
                            timestamp: formatTimestamp(
                              entry().date_updated,
                              preferences().language,
                            ),
                          })}
                        </p>
                      </Show>
                    </div>
                  )}
                </Show>
              </Show>
            </Show>
            <DiaryEditor
              content={content()}
              documentGeneration={documentGeneration()}
              locked={currentLocked()}
              entryMetadata={entryMetadata()}
              onEntryMetadataChange={(meta) => {
                setEntryMetadata(meta);
                const id = pendingEntryId();
                if (id !== null) {
                  lifecycle.debouncedSave(
                    id,
                    title(),
                    content(),
                    computeIsEmpty(editorInstance(), content()),
                    // Not entryMetadata(): a read right after the setter returns the old value.
                    meta,
                  );
                }
              }}
              onUpdate={handleContentUpdate}
              onSetContent={emptyCheck.setEditorIsEmpty}
              placeholder={t('editor.editorPlaceholder')}
              onEditorReady={setEditorInstance}
              spellCheck={preferences().enableSpellcheck}
              onImportMarkdown={handleImportMarkdown}
            />
          </div>
        </div>
      </div>

      {/* Import markdown error banner */}
      <Show when={importError()}>
        <div class="px-6 pt-2">
          <div role="alert" class="flex items-center justify-between gap-2 rounded-md p-3 bg-error">
            <p class="text-sm text-error">{importError()}</p>
            <button
              onClick={() => setImportError(null)}
              class="flex-shrink-0 text-sm text-error hover:opacity-75"
              aria-label={t('common.close')}
            >
              ×
            </button>
          </div>
        </div>
      </Show>

      {/* Footer with word count and save status */}
      <div class="px-6">
        <div class="writing-footer mx-auto max-w-3xl w-full flex flex-wrap items-center gap-x-5 gap-y-2 border-t py-2 border-primary">
          <Show when={pendingEntryId() !== null}>
            <EntryTags
              entryId={pendingEntryId()!}
              documentGeneration={documentGeneration()}
              locked={currentLocked()}
            />
            <EntryAttachments
              entryId={pendingEntryId()!}
              locked={currentLocked()}
              editor={editorInstance()}
            />
          </Show>
          <Show when={saveNotice()}>
            {(notice) => (
              <p role="alert" class="text-sm text-error">
                {notice() === 'failed' ? t('editor.notSaved') : t('editor.clearProtected')}
              </p>
            )}
          </Show>
          <Show when={saveNotice() === 'failed'}>
            <button
              type="button"
              class="text-sm underline"
              onClick={() => {
                if (pendingEntryId() === null) lifecycle.startEntryCreation('retry');
                else void lifecycle.flushCurrent('retry').catch(() => undefined);
              }}
            >
              {t('common.save')}
            </button>
          </Show>
          {isSaving() && <p class="text-sm text-tertiary">{t('editor.saving')}</p>}
          <div class="ml-auto whitespace-nowrap">
            <WordCount count={wordCount()} />
          </div>
        </div>
      </div>
    </div>
  );
}
