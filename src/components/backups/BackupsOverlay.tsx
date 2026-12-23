import BackupsPanel from './BackupsPanel';
import PanelOverlay from '../ui/PanelOverlay';
import { useI18n } from '../../i18n';

interface BackupsOverlayProps {
  isOpen: boolean;
  onClose: () => void;
  /** Pre-auth mode — see {@link BackupsPanel}. */
  reduced?: boolean;
}

/**
 * Standalone dialog around {@link BackupsPanel}.
 *
 * Exists for the pre-auth case: inside the app the panel already has a home in Preferences,
 * but the unlock screen has no Preferences to put it in — and the moment the journal will
 * not open is exactly the moment someone needs to see what backups exist.
 */
export default function BackupsOverlay(props: BackupsOverlayProps) {
  const t = useI18n();

  return (
    <PanelOverlay
      isOpen={props.isOpen}
      onClose={props.onClose}
      title={t('prefs.backups.title')}
      testId="backups-overlay"
    >
      <BackupsPanel isVisible={() => props.isOpen} reduced={props.reduced} />
    </PanelOverlay>
  );
}
