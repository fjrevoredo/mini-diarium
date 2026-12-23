import { createEffect } from 'solid-js';
import { pluginsVersion } from '../state/plugins';
import type { PluginInfo } from './tauri';

/**
 * Loads a list of plugins at the start and after each change of the plugins.
 *
 * Does not change the list while `isBusy`: a change that arrives in a run is applied after it.
 */
export function createPluginListLoader(
  load: () => Promise<PluginInfo[]>,
  isBusy: () => boolean,
  onLoaded: (plugins: PluginInfo[]) => void,
  onError: (error: unknown) => void,
): void {
  let loaded: number | undefined;
  createEffect(
    () => ({ version: pluginsVersion(), busy: isBusy() }),
    ({ version, busy }) => {
      if (busy || version === loaded) return;
      let current = true;
      load().then(
        (plugins) => {
          if (!current) return;
          loaded = version;
          onLoaded(plugins);
        },
        (error: unknown) => {
          if (current) onError(error);
        },
      );
      return () => {
        current = false;
      };
    },
  );
}
