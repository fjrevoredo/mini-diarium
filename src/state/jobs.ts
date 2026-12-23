import { createSignal, untrack } from 'solid-js';
import * as tauri from '../lib/tauri';
import { createLogger } from '../lib/logger';
import { captureEditorSession, editorDraining, editorSession } from './editorSession';

const log = createLogger('Jobs');

/** The backend message of a cancelled import or export. */
export const JOB_CANCELLED = 'The operation was cancelled';
const PROGRESS_INTERVAL_MS = 250;

export type JobKind = 'import' | 'export';
type ActiveJob = { id: string; byUser: boolean };

let active: ActiveJob | undefined;
const [jobProgress, setJobProgress] = createSignal<tauri.JobProgress | null>(null);
/** The kind of a job that something else than its Cancel button stopped, usually a lock. */
const [interruptedJob, setInterruptedJob] = createSignal<JobKind | null>(null);
const [jobState, setJobState] = createSignal<'running' | 'stopping' | null>(null);
export { jobProgress, interruptedJob, jobState };

export function clearInterruptedJob(): void {
  setInterruptedJob(null);
}

export function isJobCancelled(err: unknown): boolean {
  return (err instanceof Error ? err.message : err) === JOB_CANCELLED;
}

function cancel(byUser: boolean): void {
  if (!active) return;
  active.byUser ||= byUser;
  setJobState('stopping');
  void tauri.cancelJob(active.id).catch(() => log.warn('Job cancellation unavailable'));
}

/** For the Cancel button. The job then ends with an error or, if it was too late, a result. */
export function cancelJobByUser(): void {
  cancel(true);
}

/**
 * For every flow that locks, switches, replaces or closes the journal. Call it before the
 * editor is drained: a save waits for the journal, and the job can hold it.
 */
export function cancelJobForTransition(): void {
  cancel(false);
}

/** Runs one import or export and publishes its progress. */
export async function runJob<T>(
  kind: JobKind,
  start: (job: tauri.JobRef) => Promise<T>,
): Promise<T> {
  if (editorDraining()) throw new Error(JOB_CANCELLED);
  const job: ActiveJob = { id: crypto.randomUUID(), byUser: false };
  const session = captureEditorSession();
  active = job;
  setInterruptedJob(null);
  setJobProgress(null);
  setJobState('running');
  const timer = setInterval(() => {
    void tauri
      .getJobProgress(job.id)
      .then((progress) => {
        if (active === job && progress) setJobProgress(progress);
      })
      .catch(() => log.warn('Job progress unavailable'));
  }, PROGRESS_INTERVAL_MS);
  try {
    return await start({ jobId: job.id, session });
  } catch (err) {
    // A job can end after the user has unlocked again. The notice would then wait for the next
    // lock, where it is wrong.
    const current = untrack(editorSession);
    const unlockedAgain = current !== null && current !== session;
    if (isJobCancelled(err) && !job.byUser && !unlockedAgain) setInterruptedJob(kind);
    throw err;
  } finally {
    clearInterval(timer);
    if (active === job) {
      active = undefined;
      setJobState(null);
    }
  }
}
