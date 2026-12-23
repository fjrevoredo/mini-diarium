import ConfirmDialog from '../overlays/ConfirmDialog';
import PanelOverlay from '../ui/PanelOverlay';
import PluginsPanel from './PluginsPanel';
import { useI18n } from '../../i18n';

interface PluginsOverlayProps {
  isOpen: boolean;
  onClose: () => void;
}

/** {@link PluginsPanel} for the unlock screen. Plugins belong to the app, not to a journal. */
export default function PluginsOverlay(props: PluginsOverlayProps) {
  const t = useI18n();

  return (
    <>
      <PanelOverlay
        isOpen={props.isOpen}
        onClose={props.onClose}
        title={t('plugins.title')}
        testId="plugins-overlay"
      >
        <PluginsPanel isVisible={() => props.isOpen} />
      </PanelOverlay>
      {/* The one in MainLayout is not mounted on the unlock screen. */}
      <ConfirmDialog />
    </>
  );
}
