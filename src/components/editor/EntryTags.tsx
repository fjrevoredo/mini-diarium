import { createSignal, createMemo, createEffect, For, Show } from 'solid-js';
import { Tag as TagIcon } from '@lucide/solid';
import { useI18n } from '../../i18n';
import {
  type Tag,
  getTagsForEntry,
  createTag,
  addTagToEntry,
  removeTagFromEntry,
} from '../../lib/tauri';
import {
  allTags,
  activeTagFilter,
  setTagFilter,
  clearTagFilter,
  loadAllTags,
  refreshTagFilter,
} from '../../state/tags';
import { setIsTagManagerOpen, setIsSidebarCollapsed } from '../../state/ui';
import { mapTauriError } from '../../lib/errors';
import { claimEscape } from '../../lib/escape-claim';
import { editorSession } from '../../state/editorSession';

interface EntryTagsProps {
  entryId: number;
  /** Logical document generation owned by EditorPanel — guards delayed tag replies. */
  documentGeneration?: number;
  /** When true the entry is locked: adding/removing tags is disabled (TODO-0071). */
  locked?: boolean;
}

export default function EntryTags(props: EntryTagsProps) {
  const t = useI18n();

  const [entryTagIds, setEntryTagIds] = createSignal<number[]>([]);
  const entryTags = createMemo(() => {
    const tagMap = new Map(allTags().map((t) => [t.id, t]));
    return entryTagIds()
      .map((id) => tagMap.get(id))
      .filter((t): t is Tag => t !== undefined)
      .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  });
  const [isDropdownOpen, setIsDropdownOpen] = createSignal(false);
  const [newTagName, setNewTagName] = createSignal('');
  const [error, setError] = createSignal<string | null>(null);

  let inputRef: HTMLInputElement | undefined;
  let dropdownRef: HTMLDivElement | undefined;

  // Load tags for this entry whenever entryId or logical document generation changes,
  // clearing prior document tags immediately so stale chips never flash during load.
  createEffect(
    () => ({ id: props.entryId, gen: props.documentGeneration }),
    ({ id, gen }) => {
      setError(null);
      setEntryTagIds([]);
      setIsDropdownOpen(false);
      setNewTagName('');
      void loadEntryTags(id, gen);
    },
  );

  // If the entry becomes locked while the add-tag dropdown is open, close it so its
  // outside-click listener is torn down and no stale mutation UI remains.
  createEffect(
    () => props.locked,
    (locked) => {
      if (locked) setIsDropdownOpen(false);
    },
  );

  const captureTagTarget = (entryId: number, gen = props.documentGeneration) => {
    const session = editorSession();
    return {
      session,
      isSameSession: () => editorSession() === session,
      isStillCurrent: () =>
        editorSession() === session &&
        props.entryId === entryId &&
        props.documentGeneration === gen,
    };
  };

  const loadEntryTags = async (id: number, gen = props.documentGeneration) => {
    const { isStillCurrent } = captureTagTarget(id, gen);
    try {
      const tags = await getTagsForEntry(id);
      if (!isStillCurrent()) return;
      setEntryTagIds(tags.map((t) => t.id));
    } catch (err) {
      if (!isStillCurrent()) return;
      setError(mapTauriError(err, t));
    }
  };

  const handleTagFilterClick = (tag: Tag) => {
    if (activeTagFilter()?.id === tag.id) {
      clearTagFilter();
    } else {
      void setTagFilter(tag);
      setIsSidebarCollapsed(false);
    }
  };

  const handleRemoveTag = async (tagId: number) => {
    if (props.locked) return;
    const entryId = props.entryId;
    const { session, isSameSession, isStillCurrent } = captureTagTarget(entryId);
    if (!session) return;
    try {
      await removeTagFromEntry(session, entryId, tagId);
      if (isSameSession()) {
        void refreshTagFilter();
      }
      if (!isStillCurrent()) return;
      setEntryTagIds((prev) => prev.filter((id) => id !== tagId));
    } catch (err) {
      if (!isStillCurrent()) return;
      setError(mapTauriError(err, t));
    }
  };

  const handleAddExistingTag = async (tag: Tag) => {
    if (props.locked) return;
    const entryId = props.entryId;
    const { session, isSameSession, isStillCurrent } = captureTagTarget(entryId);
    if (!session) return;
    try {
      await addTagToEntry(session, entryId, tag.id);
      if (isSameSession()) {
        void refreshTagFilter();
      }
      if (!isStillCurrent()) return;
      setEntryTagIds((prev) => (prev.includes(tag.id) ? prev : [...prev, tag.id]));
      setIsDropdownOpen(false);
      setNewTagName('');
    } catch (err) {
      if (!isStillCurrent()) return;
      setError(mapTauriError(err, t));
    }
  };

  const handleCreateTag = async () => {
    if (props.locked) return;
    const name = newTagName().trim();
    if (!name) return;
    const entryId = props.entryId;
    const { session, isSameSession, isStillCurrent } = captureTagTarget(entryId);
    if (!session) return;
    try {
      const tag = await createTag(session, name);
      if (!isStillCurrent() || props.locked) {
        if (isSameSession()) void loadAllTags();
        return;
      }
      await addTagToEntry(session, entryId, tag.id);
      if (isSameSession()) {
        await loadAllTags();
        void refreshTagFilter();
      }
      if (!isStillCurrent()) return;
      setEntryTagIds((prev) => (prev.includes(tag.id) ? prev : [...prev, tag.id]));
      setIsDropdownOpen(false);
      setNewTagName('');
    } catch (err) {
      if (!isStillCurrent()) return;
      setError(mapTauriError(err, t));
    }
  };

  const handleInputKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      void handleCreateTag();
    } else if (e.key === 'Escape') {
      // Claim the key so MainLayout's global Escape action (e.g. Quit) skips it.
      claimEscape(e);
      e.preventDefault();
      setIsDropdownOpen(false);
      setNewTagName('');
    }
  };

  // Close dropdown when clicking outside
  const handleDocumentClick = (e: MouseEvent) => {
    if (
      dropdownRef &&
      !dropdownRef.contains(e.target as Node) &&
      !(e.target as Element).closest('[data-tag-add-button]')
    ) {
      setIsDropdownOpen(false);
      setNewTagName('');
    }
  };

  createEffect(isDropdownOpen, (open) => {
    if (open) {
      document.addEventListener('mousedown', handleDocumentClick);
      // Focus input after open
      setTimeout(() => inputRef?.focus(), 0);
    } else {
      document.removeEventListener('mousedown', handleDocumentClick);
    }
    return () => document.removeEventListener('mousedown', handleDocumentClick);
  });

  const availableTags = () => {
    const existing = new Set(entryTags().map((t) => t.id));
    return allTags().filter((t) => !existing.has(t.id));
  };

  const filteredTags = () => {
    const q = newTagName().trim().toLowerCase();
    if (!q) return availableTags();
    return availableTags().filter((t) => t.name.toLowerCase().includes(q));
  };

  const manageButton = () => (
    <button
      onClick={() => {
        setIsDropdownOpen(false);
        setIsTagManagerOpen(true);
      }}
      class="footer-action"
      type="button"
    >
      {t('tags.manageTags')}
    </button>
  );
  return (
    <div class="flex flex-wrap items-center gap-1.5 text-xs">
      <Show when={!props.locked}>
        <div class="relative">
          <button
            data-tag-add-button
            onClick={() => setIsDropdownOpen((o) => !o)}
            class="footer-action"
            title={t('tags.addTag')}
            type="button"
          >
            <TagIcon size={16} aria-hidden="true" /> {t('tags.addTag')}
          </button>

          <Show when={isDropdownOpen()}>
            <div
              ref={(el) => {
                dropdownRef = el;
              }}
              class="absolute bottom-full left-0 z-50 mb-1 min-w-48 border rounded-md shadow-lg bg-secondary border-primary"
            >
              <div class="border-b p-2 border-primary">
                <input
                  ref={(el) => {
                    inputRef = el;
                  }}
                  type="text"
                  value={newTagName()}
                  onInput={(e) => setNewTagName(e.currentTarget.value)}
                  onKeyDown={handleInputKeyDown}
                  placeholder={t('tags.newTag')}
                  class="w-full border rounded px-2 py-1 text-xs bg-primary text-primary border-primary focus:outline-none focus:border-secondary"
                />
              </div>
              <div class="max-h-40 overflow-y-auto">
                <Show
                  when={filteredTags().length > 0 || newTagName().trim()}
                  fallback={<p class="px-3 py-2 text-xs text-tertiary">{t('tags.noTags')}</p>}
                >
                  <For each={filteredTags()}>
                    {(tag) => (
                      <button
                        onClick={() => void handleAddExistingTag(tag)}
                        class="w-full px-3 py-1.5 text-left text-xs text-primary hover:bg-tertiary"
                        type="button"
                      >
                        {tag.name}
                      </button>
                    )}
                  </For>
                  <Show
                    when={
                      newTagName().trim() &&
                      !allTags().some(
                        (t) => t.name.toLowerCase() === newTagName().trim().toLowerCase(),
                      )
                    }
                  >
                    <button
                      onClick={() => void handleCreateTag()}
                      class="text-accent w-full px-3 py-1.5 text-left text-xs hover:bg-tertiary"
                      type="button"
                    >
                      {t('tags.create', { name: newTagName().trim() })}
                    </button>
                  </Show>
                </Show>
              </div>
              <div class="border-t px-3 border-primary">{manageButton()}</div>
            </div>
          </Show>
        </div>
      </Show>

      <Show when={entryTags().length > 0}>
        <div class="footer-chips">
          <For each={entryTags()}>
            {(tag) => (
              <span
                class={`inline-flex items-center gap-1 border rounded-full px-2 py-0.5 transition-colors ${activeTagFilter()?.id === tag.id ? 'text-accent border-accent bg-tertiary' : 'bg-tertiary text-secondary border-primary'}`}
              >
                <button
                  type="button"
                  onClick={() => handleTagFilterClick(tag)}
                  class="hover:opacity-75"
                  title={
                    activeTagFilter()?.id === tag.id ? t('tags.clearFilter') : t('tags.filterByTag')
                  }
                >
                  {tag.name}
                </button>
                <Show when={!props.locked}>
                  <button
                    onClick={() => void handleRemoveTag(tag.id)}
                    class="leading-none text-tertiary hover:text-primary"
                    aria-label={`Remove tag ${tag.name}`}
                    type="button"
                  >
                    ×
                  </button>
                </Show>
              </span>
            )}
          </For>
        </div>
      </Show>

      <Show when={props.locked}>{manageButton()}</Show>

      <Show when={error()}>
        <span class="text-error">{error()}</span>
      </Show>
    </div>
  );
}
