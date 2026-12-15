import { createImmediateValue } from '../lib/createImmediateValue';
import { createLogger } from '../lib/logger';
import { getDailyHeadings, setDailyHeadings } from '../lib/tauri';

const log = createLogger('Templates');

/**
 * `ready` means that `dailyHeadings()` is the stored list. In the other states an empty list
 * can hide stored headings, and a save would replace them, so the editor UI must wait.
 */
export type DailyHeadingsStatus = 'loading' | 'ready' | 'failed';

const [dailyHeadings, setHeadings] = createImmediateValue<readonly string[]>([]);
const [dailyHeadingsStatus, setStatus] = createImmediateValue<DailyHeadingsStatus>('loading');

// Bumped by a session reset. A reply from an older session is dropped.
let sessionToken = 0;
// Bumped by every load, by every finished save, and by a session reset. A load writes its
// reply only while its token is current, so it never overwrites a newer list.
let loadToken = 0;
// Saves run one after the other, so the last edit wins.
let saveQueue: Promise<void> = Promise.resolve();

export function resetTemplatesState(): void {
  sessionToken++;
  loadToken++;
  saveQueue = Promise.resolve();
  setHeadings([]);
  setStatus('loading');
}

/** Loads the daily headings. Never rejects: a failed read must not affect an open journal. */
export async function loadDailyHeadings(): Promise<void> {
  const token = ++loadToken;
  setStatus('loading');
  try {
    const headings = await getDailyHeadings();
    if (token !== loadToken) return;
    setHeadings(headings);
    setStatus('ready');
  } catch (err) {
    if (token !== loadToken) return;
    setStatus('failed');
    // Backend errors of this command never contain heading text.
    log.warn('Failed to load the daily headings:', err);
  }
}

/**
 * Saves the full list for the session that the caller captured. Rejects when the save fails;
 * the state then keeps the last stored list. A result that arrives after a session reset is
 * dropped, also when it is an error.
 */
export function saveDailyHeadings(session: string, headings: readonly string[]): Promise<void> {
  const token = sessionToken;
  const save = saveQueue.then(async () => {
    if (token !== sessionToken) return;
    try {
      const stored = await setDailyHeadings(session, headings);
      if (token !== sessionToken) return;
      loadToken++;
      setHeadings(stored);
      setStatus('ready');
    } catch (err) {
      if (token === sessionToken) throw err;
    }
  });
  saveQueue = save.catch(() => undefined);
  return save;
}

export { dailyHeadings, dailyHeadingsStatus };
