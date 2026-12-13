import { editorSession } from '../../../state/editorSession';
import { createImmediateValue } from '../../../lib/createImmediateValue';

export type SaveReceipt = 'saved' | 'deleted' | 'protected' | 'refused' | 'stale' | 'failed';
export const [saveNotice, setSaveNotice] = createImmediateValue<'failed' | 'protected' | null>(
  null,
);

// The tail outlives EditorPanel so a Timeline disposal cannot race a remount.
// Only the newest tail removes itself. Rejection never poisons the next write.
const tails = new Map<string, Promise<void>>();
export function serialized<T>(session: string, run: () => Promise<T>): Promise<T> {
  const prior = tails.get(session) ?? Promise.resolve();
  const task = prior.then(run);
  const finish = () => {
    if (tails.get(session) === tail) tails.delete(session);
  };
  const tail = task.then(finish, finish);
  tails.set(session, tail);
  return task;
}

export async function retryBusy<T>(
  session: string,
  run: () => Promise<T>,
  attempt = 0,
): Promise<T> {
  if (session !== editorSession()) throw new Error('Journal session changed');
  try {
    return await run();
  } catch (error) {
    // Retry only contention with a known rollback. Never replay an ambiguous IPC failure.
    if (attempt >= 2 || !/database (?:is )?(?:locked|busy)|SQLITE_BUSY/i.test(String(error)))
      throw error;
    await new Promise((resolve) => setTimeout(resolve, 100 * 2 ** attempt));
    return retryBusy(session, run, attempt + 1);
  }
}

export function revisions() {
  let edited = 0;
  let durable = 0;
  let pending: { revision: number; receipt: Promise<SaveReceipt> } | undefined;
  return {
    edit() {
      edited++;
    },
    dirty() {
      return edited !== durable || !!pending;
    },
    submit(session: string, write: () => Promise<SaveReceipt>) {
      const revision = edited;
      if (pending?.revision === revision) return pending.receipt;
      if (durable === revision) return Promise.resolve<SaveReceipt>('saved');
      const receipt = serialized(session, async (): Promise<SaveReceipt> => {
        try {
          const outcome = await retryBusy(session, write);
          if (session !== editorSession()) return 'stale';
          if (outcome === 'saved' || outcome === 'deleted') durable = revision;
          return outcome;
        } catch {
          return session === editorSession() ? 'failed' : 'stale';
        } finally {
          if (pending?.revision === revision) pending = undefined;
        }
      });
      pending = { revision, receipt };
      return receipt;
    },
  };
}
