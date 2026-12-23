import { createEffect, For } from 'solid-js';
import type { PluginInfo } from '../../lib/tauri';
import { visibleText } from '../../lib/untrusted-text';

interface PluginSelectProps {
  id: string;
  plugins: PluginInfo[];
  value: string;
  disabled: boolean;
  onChange: (pluginId: string) => void;
}

/** The format field of the Import and Export dialogs. */
export default function PluginSelect(props: PluginSelectProps) {
  let select!: HTMLSelectElement;

  // When the options change, the browser selects another option on its own. An effect runs after
  // the new options are in the document, so it can set the correct value.
  createEffect(
    () => ({ value: props.value, plugins: props.plugins }),
    ({ value }) => {
      select.value = value;
    },
  );

  return (
    <select
      ref={select}
      id={props.id}
      onChange={(e) => props.onChange(e.currentTarget.value)}
      disabled={props.disabled}
      class="w-full rounded-md border border-primary px-3 py-2 text-sm text-primary bg-primary focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-blue-500 disabled:bg-tertiary disabled:cursor-not-allowed"
    >
      <For each={props.plugins}>
        {(plugin) => <option value={plugin.id}>{visibleText(plugin.name)}</option>}
      </For>
    </select>
  );
}
