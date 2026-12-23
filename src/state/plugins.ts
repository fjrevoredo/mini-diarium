import { createSignal } from 'solid-js';
import type { PluginOverview } from '../lib/tauri';

/** Goes up when the plugins can have changed. Read it to load a list of plugins again. */
const [pluginsVersion, setPluginsVersion] = createSignal(0);
export { pluginsVersion };

/**
 * Runs an install, remove or reload. The version goes up also after a failure, because the
 * backend then reads the plugins folder again.
 */
export async function changePlugins(change: () => Promise<PluginOverview>): Promise<void> {
  try {
    await change();
  } finally {
    setPluginsVersion((version) => version + 1);
  }
}
