import { For } from 'solid-js';
import { visibleText } from '../../lib/untrusted-text';

export interface PluginFact {
  label: string;
  value: string;
}

/** Labels and values of a plugin. The values are text of the script. */
export default function PluginFacts(props: { facts: PluginFact[]; class?: string }) {
  return (
    <dl class={props.class}>
      <For each={props.facts}>
        {(fact) => (
          <div class="min-w-0 break-words">
            <dt class="inline font-medium text-tertiary">{fact.label}</dt>{' '}
            <dd class="inline text-secondary">{visibleText(fact.value)}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

export const formatExtensions = (extensions: string[]) =>
  extensions.map((extension) => `.${extension}`).join(', ');
