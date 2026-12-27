import { invoke } from '@tauri-apps/api/core';

// Tag commands
export interface Tag {
  id: number;
  name: string;
  created_at: string;
}

export async function createTag(session: string, name: string): Promise<Tag> {
  return await invoke('create_tag', { session, name });
}

export async function getAllTags(): Promise<Tag[]> {
  return await invoke('get_all_tags');
}

export async function renameTag(session: string, id: number, name: string): Promise<void> {
  await invoke('rename_tag', { session, id, name });
}

export async function deleteTag(session: string, id: number): Promise<void> {
  await invoke('delete_tag', { session, id });
}

export async function addTagToEntry(
  session: string,
  entryId: number,
  tagId: number,
): Promise<void> {
  await invoke('add_tag_to_entry', { session, entryId, tagId });
}

export async function removeTagFromEntry(
  session: string,
  entryId: number,
  tagId: number,
): Promise<void> {
  await invoke('remove_tag_from_entry', { session, entryId, tagId });
}

export async function getTagsForEntry(entryId: number): Promise<Tag[]> {
  return await invoke('get_tags_for_entry', { entryId });
}

export async function getEntryDatesByTag(tagId: number): Promise<string[]> {
  return await invoke('get_entry_dates_by_tag', { tagId });
}
