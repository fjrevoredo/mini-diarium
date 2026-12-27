import { invoke } from '@tauri-apps/api/core';

// File utility commands
export async function readFileBytes(path: string): Promise<number[]> {
  return await invoke('read_file_bytes', { path });
}

export async function readTextFile(path: string): Promise<string> {
  return await invoke('read_text_file', { path });
}

export async function writePdfFile(
  filePath: string,
  bytes: number[],
  session: string,
  jobToken: string,
): Promise<void> {
  await invoke('write_pdf_file', { filePath, bytes, session, jobToken });
}

export async function retirePdfExport(jobToken: string): Promise<void> {
  await invoke('retire_pdf_export', { jobToken });
}
