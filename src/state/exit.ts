import { emit, listen } from '@tauri-apps/api/event';
import { acquireInputFreeze } from '../lib/input-freeze';
import { drainEditor, editorSession } from './editorSession';
import { executeCleanupCallbacks } from './entries';
import { cancelJobForTransition } from './jobs';
import { setSaveNotice } from '../components/layout/editor-panel/saveQueue';

type Attempt = { id: string; cancel: () => void };

// The native owner decides whether to destroy the window. Keep input blocked
// after acknowledging success, including through the final snapshot.
export async function installExitHandler() {
  let active: Attempt | undefined;
  const cancel = await listen<string>('exit-cancelled', ({ payload }) => {
    if (active?.id === payload) active.cancel();
  });

  async function close(id: string) {
    if (active) return;
    let cancelAttempt!: () => void;
    const cancelled = new Promise<void>((resolve) => {
      cancelAttempt = resolve;
    });
    active = { id, cancel: cancelAttempt };
    const receipt = 'editor-flushed-' + id;
    try {
      cancelJobForTransition();
      await drainEditor(async () => {
        const session = editorSession();
        const releaseFreeze = acquireInputFreeze();
        try {
          const saved = await Promise.race([executeCleanupCallbacks().then(() => true), cancelled]);
          if (!saved) {
            if (session && session === editorSession()) setSaveNotice('failed');
            return;
          }
          await emit(receipt, true);
          await cancelled;
        } finally {
          releaseFreeze();
        }
      });
    } catch {
      // A concurrent transition or a rejected save vetoes close. Native timeout
      // also cancels the request if even the negative receipt cannot be sent.
      await emit(receipt, false).catch(() => undefined);
    } finally {
      active = undefined;
    }
  }

  try {
    const request = await listen<string>('flush-before-exit', ({ payload }) => void close(payload));
    return () => {
      request();
      cancel();
      active?.cancel();
    };
  } catch (error) {
    cancel();
    throw error;
  }
}
