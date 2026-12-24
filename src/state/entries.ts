import { createSignal, untrack } from 'solid-js';
import { createImmediateValue } from '../lib/createImmediateValue';
import { refreshTagFilter } from './tags';
import { getAllEntryDates, getLockedEntryDates } from '../lib/tauri';
import { setSaveNotice } from '../components/layout/editor-panel/saveQueue';

// List of all entry dates
const [entryDates, publishDates] = createImmediateValue<string[]>([]);
let membershipRequest = 0;
let lockedRequest = 0;
const [contentVersion, setContentVersion] = createImmediateValue<number>(0);

export function entryContentChanged(): void {
  setContentVersion(untrack(contentVersion) + 1);
}

function setEntryDates(dates: string[]): void {
  membershipRequest++;
  publishDates(dates);
}

export async function loadEntryDates(): Promise<void> {
  const request = ++membershipRequest;
  const dates = await getAllEntryDates();
  if (request === membershipRequest) publishDates(dates);
}

// Only structural changes can alter calendar membership. Do not make a durable
// write depend on a secondary read, or let an old read repopulate a locked session.
export async function refreshEntryMembership(): Promise<void> {
  entryContentChanged();
  const filter = refreshTagFilter();
  try {
    await loadEntryDates();
  } catch {
    // Keep the last known membership until a later refresh succeeds.
  }
  await filter;
}

// Dates (YYYY-MM-DD) that have at least one locked entry — feeds calendar/timeline indicators.
const [lockedDates, setLockedDates] = createImmediateValue<string[]>([]);

// Monotonic counter bumped on every lock toggle so resources keyed on it refetch.
const [lockVersion, setLockVersion] = createImmediateValue<number>(0);

// Save state
const [isSaving, setIsSaving] = createSignal(false);

/** Refreshes the set of dates that have locked entries and bumps the lock version. */
export async function refreshLockedDates(): Promise<void> {
  const request = ++lockedRequest;
  try {
    // `?? []` guards the string[] signal against a null/undefined IPC result.
    const dates = await getLockedEntryDates();
    if (request === lockedRequest) setLockedDates(dates ?? []);
  } catch {
    // Non-fatal: indicators are cosmetic. Leave the previous set in place.
  }
  if (request === lockedRequest) setLockVersion(lockVersion() + 1);
}

export function resetEntriesState(): void {
  setEntryDates([]);
  setContentVersion(0);
  lockedRequest++;
  setLockedDates([]);
  setLockVersion(0);
  setIsSaving(false);
  setSaveNotice(null);
}

// Cleanup callback system
let cleanupCallbacks: (() => void | Promise<void>)[] = [];

export function registerCleanupCallback(
  callback: () => void | Promise<void>,
  phase: 'before-flush' | 'flush' = 'flush',
): () => void {
  if (phase === 'before-flush') cleanupCallbacks.unshift(callback);
  else cleanupCallbacks.push(callback);
  return () => {
    cleanupCallbacks = cleanupCallbacks.filter((registered) => registered !== callback);
  };
}

export async function executeCleanupCallbacks(): Promise<void> {
  for (const callback of [...cleanupCallbacks]) {
    await callback();
  }
}

/**
 * Reload-without-saving callback system.
 *
 * Mirrors the cleanup-callback system above, but for the opposite situation: the journal's
 * content changed out from under the app *without* a lock/unlock cycle (currently only a
 * whole-journal restore, Task 4.2), so the editor's in-memory entry state is stale — and
 * flushing it, the way a cleanup callback would, writes pre-restore content back over the
 * restored entry. A registered callback must discard its held entry state (e.g. via
 * `clearEntryFromEditor`, which nulls `pendingEntryId` and makes any incidental flush that
 * follows a no-op — see `useEntryPersistence`'s hydration-identity guard) before it re-fetches.
 */
let reloadCallbacks: (() => void | Promise<void>)[] = [];

export function registerReloadCallback(callback: () => void | Promise<void>): () => void {
  reloadCallbacks.push(callback);
  return () => {
    reloadCallbacks = reloadCallbacks.filter((registered) => registered !== callback);
  };
}

export async function executeReloadCallbacks(): Promise<void> {
  for (const callback of [...reloadCallbacks]) {
    await callback();
  }
}

/**
 * Entries-added callback system, for entries that something other than the editor added to the
 * open journal (an import). Unlike a reload callback, a registered callback must keep the open
 * entry and all text that is not saved yet.
 */
let entriesAddedCallbacks: (() => Promise<void>)[] = [];
let addedVersion = 0;

/** Changes when entries are added. A read of a day that spans a change can miss the entries. */
export const entriesAddedVersion = (): number => addedVersion;

export function registerEntriesAddedCallback(callback: () => Promise<void>): () => void {
  entriesAddedCallbacks.push(callback);
  return () => {
    entriesAddedCallbacks = entriesAddedCallbacks.filter((registered) => registered !== callback);
  };
}

export async function executeEntriesAddedCallbacks(): Promise<void> {
  addedVersion++;
  await Promise.all(entriesAddedCallbacks.map((callback) => callback()));
}

/**
 * Navigation-guard registry (TODO-0104). Mirrors the cleanup-/reload-callback systems
 * above, but for a third situation: a navigation-away action wants to ask "may I proceed?"
 * before mutating navigation state, because proceeding would silently erase real content.
 *
 * A registered guard returns `false` to deny the navigation (the caller must abort and
 * leave state untouched) or `true` to allow it. In practice only one guard is ever
 * registered at a time (one live `EditorPanel` instance), but the array-based registry
 * keeps this consistent with `registerCleanupCallback`/`registerReloadCallback` rather
 * than introducing a single-callback special case.
 */
let navigationGuards: (() => Promise<boolean>)[] = [];

export function registerNavigationGuard(callback: () => Promise<boolean>): () => void {
  navigationGuards.push(callback);
  return () => {
    navigationGuards = navigationGuards.filter((registered) => registered !== callback);
  };
}

/**
 * Awaits every registered guard in sequence, short-circuiting the instant one denies —
 * subsequent guards are never invoked once a denial is found. Resolves `true` when the
 * registry is empty or every guard approves.
 */
export async function requestNavigationConsent(): Promise<boolean> {
  for (const guard of [...navigationGuards]) {
    if (!(await guard())) return false;
  }
  return true;
}

export {
  entryDates,
  contentVersion,
  setEntryDates,
  lockedDates,
  setLockedDates,
  lockVersion,
  isSaving,
  setIsSaving,
};
