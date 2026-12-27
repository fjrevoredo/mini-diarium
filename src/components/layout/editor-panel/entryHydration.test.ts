import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { DiaryEntry, EntryMetadata } from '../../../lib/tauri';
import { clearEntryFromEditor, commitEntryToEditor } from './entryHydration';

describe('editor hydration', () => {
  it('exposes an entire entry and its cleared state synchronously to a following save', () => {
    const state = createRoot((dispose) => {
      const [index, setCurrentIndex] = createSignal(0);
      const [id, setPendingEntryId] = createSignal<number | null>(null);
      const [title, setTitle] = createSignal('');
      const [content, setContent] = createSignal('');
      const [, setWordCount] = createSignal(0);
      const [, setEntryMetadata] = createSignal<EntryMetadata | null>(null);
      const [hydrated, setHydratedEntryId] = createSignal<number | null>(null);
      const [generation, setGeneration] = createSignal(0);
      const targets = {
        setCurrentIndex,
        setPendingEntryId,
        setTitle,
        setContent,
        setWordCount,
        setEntryMetadata,
        setHydratedEntryId,
        bumpDocumentGeneration: () => setGeneration((g) => g + 1),
      };
      return {
        targets,
        snapshot: () => [index(), id(), title(), content(), hydrated(), generation()],
        dispose,
      };
    });
    const entry: DiaryEntry = {
      id: 12,
      date: '2026-12-07',
      title: 'Title',
      text: '<p>Body</p>',
      word_count: 1,
      date_created: '',
      date_updated: '',
      locked: false,
    };

    commitEntryToEditor(state.targets, entry, entry.text, 1);
    expect(state.snapshot()).toEqual([1, 12, 'Title', '<p>Body</p>', 12, 1]);

    clearEntryFromEditor(state.targets);
    expect(state.snapshot()).toEqual([0, null, '', '', null, 2]);
    state.dispose();
  });
});
