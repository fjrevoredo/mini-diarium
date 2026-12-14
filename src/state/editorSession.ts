import { readEditorSession } from '../lib/tauri/entries';
import { lockJournal } from '../lib/tauri/auth';
import { untrack } from 'solid-js';
import { createImmediateBoolean, createImmediateValue } from '../lib/createImmediateValue';

const [editorSession, publish] = createImmediateValue<string | null>(null);
const [editorDraining, setDraining] = createImmediateBoolean(false);
export { editorSession, editorDraining };
let generation = 0;
let drainId = 0;

export function abortEditorDrain(): void {
  drainId++;
  setDraining(false);
}

// One identity for the entire lifetime of the mounted editor, including teardown.
export function captureEditorSession(): string {
  const session = untrack(editorSession);
  if (!session) throw new Error('Editor session unavailable');
  return session;
}

export function invalidateEditorSession(): void {
  generation++;
  publish(null);
}

export async function bootstrapEditorSession(onFailure?: (locked: boolean) => void): Promise<void> {
  const epoch = ++generation;
  try {
    const id = await readEditorSession();
    if (!id || generation !== epoch) throw new Error('Editor session unavailable');
    publish(id);
  } catch (error) {
    // Unlock has already installed a connection. A failed IPC reply must not
    // leave it accessible behind the password prompt or lock a newer session.
    if (generation === epoch) {
      publish(null);
      const locked = await lockJournal().then(
        () => true,
        () => false,
      );
      if (generation === epoch) onFailure?.(locked);
    }
    throw error;
  }
}

export async function drainEditor<T>(operation: () => Promise<T>): Promise<T> {
  if (editorDraining()) throw new Error('Journal transition already in progress');
  const id = ++drainId;
  setDraining(true);
  try {
    return await operation();
  } finally {
    if (drainId === id) setDraining(false);
  }
}

// A failed restore can leave the original connection, reopen a rollback or
// lose the connection entirely. Only publish a replacement after rehydration.
export async function reconcileRestore<T>(
  restore: () => Promise<T>,
  refresh: () => Promise<void>,
  locked: () => void,
): Promise<T> {
  const previous = captureEditorSession();
  invalidateEditorSession();
  const epoch = generation;
  try {
    return await restore();
  } finally {
    await reconcileSession(previous, epoch, refresh, locked);
  }
}

async function reconcileSession(
  previous: string,
  epoch: number,
  refresh: () => Promise<void>,
  locked: () => void,
) {
  if (generation !== epoch) return;
  try {
    const current = await readEditorSession();
    if (generation !== epoch) return;
    if (!current) {
      locked();
      return;
    }
    if (current !== previous) await refresh();
    if (generation === epoch) publish(current);
  } catch {
    // A committed restore stays committed. Never enable a stale editor on failure.
    if (generation !== epoch) return;
    try {
      await lockJournal();
    } finally {
      if (generation === epoch) locked();
    }
  }
}
