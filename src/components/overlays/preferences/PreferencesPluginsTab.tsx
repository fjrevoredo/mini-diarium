import PluginsPanel from '../../plugins/PluginsPanel';
import type { TabProps } from './shared';

/** Preferences → Plugins. The unlock screen shows the same panel in `PluginsOverlay`. */
export default function PreferencesPluginsTab(props: TabProps) {
  return (
    <div
      id="pref-panel-plugins"
      role="tabpanel"
      aria-labelledby="pref-tab-plugins"
      tabindex={0}
      class="focus:outline-none"
    >
      <PluginsPanel isVisible={props.isOpen} />
    </div>
  );
}
