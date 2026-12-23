import { invoke } from '@tauri-apps/api/core';

/** Identifies an import or export, and the journal session that it belongs to. */
export interface JobRef {
  jobId: string;
  session: string;
}

export interface JobProgress {
  bytes_read: number;
  bytes_total: number;
  entries_done: number;
  /** 0 when the number is not known. */
  entries_total: number;
}

export async function cancelJob(jobId: string): Promise<void> {
  await invoke('cancel_job', { jobId });
}

export async function getJobProgress(jobId: string): Promise<JobProgress | null> {
  return await invoke('get_job_progress', { jobId });
}
