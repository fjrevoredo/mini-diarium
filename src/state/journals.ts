import { drainEditor, invalidateEditorSession } from './editorSession';
import { createSignal } from 'solid-js';
import { createImmediateBoolean } from '../lib/createImmediateValue';
import * as tauri from '../lib/tauri';
import { executeCleanupCallbacks } from './entries';

const [journals, setJournals] = createSignal<tauri.JournalConfig[]>([]);
const [activeJournalId, setActiveJournalId] = createSignal<string | null>(null);
const [isSwitching, setIsSwitching] = createImmediateBoolean(false);
let switchInFlight = false;

export async function loadJournals(): Promise<void> {
  const [list, activeId] = await Promise.all([tauri.listJournals(), tauri.getActiveJournalId()]);
  setJournals(list);
  setActiveJournalId(activeId);
}

export async function switchJournal(id: string): Promise<void> {
  if (switchInFlight) return;
  switchInFlight = true;
  setIsSwitching(true);
  try {
    await drainEditor(async () => {
      await executeCleanupCallbacks();
      await tauri.switchJournal(id);
      invalidateEditorSession();
    });
    setActiveJournalId(id);
  } finally {
    switchInFlight = false;
    setIsSwitching(false);
  }
}

export async function addJournal(
  name: string,
  path: string,
  dbFilename?: string,
): Promise<tauri.JournalConfig> {
  const journal = await tauri.addJournal(name, path, dbFilename);
  await loadJournals();
  return journal;
}

export async function removeJournal(id: string, deleteSafetyBackups = false): Promise<boolean> {
  const warning = await (deleteSafetyBackups
    ? tauri.removeJournal(id, true)
    : tauri.removeJournal(id));
  await loadJournals();
  return warning;
}

export async function renameJournal(id: string, name: string): Promise<void> {
  await tauri.renameJournal(id, name);
  await loadJournals();
}

export { journals, activeJournalId, isSwitching };
