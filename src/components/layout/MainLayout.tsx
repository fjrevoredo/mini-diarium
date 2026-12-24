import { executeEntriesAddedCallbacks, refreshEntryMembership } from '../../state/entries';
import { loadAllTags } from '../../state/tags';
import { editorSession, editorDraining } from '../../state/editorSession';
import { createSignal, onSettled, Show } from 'solid-js';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { createLogger } from '../../lib/logger';
import Header from './Header';
import Sidebar from './Sidebar';
import EditorPanel from './EditorPanel';
import Timeline from '../timeline/Timeline';
import GoToDateOverlay from '../overlays/GoToDateOverlay';
import PreferencesOverlay from '../overlays/preferences/PreferencesOverlay';
import StatsOverlay from '../overlays/StatsOverlay';
import ImportOverlay from '../overlays/ImportOverlay';
import ExportOverlay from '../overlays/ExportOverlay';
import NotificationsOverlay from '../overlays/NotificationsOverlay';
import ProjectSupportOverlay from '../overlays/ProjectSupportOverlay';
import TagManager from '../overlays/TagManager';
import OnboardingTour from '../overlays/OnboardingOverlay';
import SearchOverlay from '../search/SearchOverlay';
import ConfirmDialog from '../overlays/ConfirmDialog';
import {
  mainView,
  isSidebarCollapsed,
  setIsSidebarCollapsed,
  isPreferencesOpen,
  setIsPreferencesOpen,
  isStatsOpen,
  setIsStatsOpen,
  isImportOpen,
  setIsImportOpen,
  isExportOpen,
  setIsExportOpen,
  isTagManagerOpen,
  setIsTagManagerOpen,
  isAnyOverlayOpen,
} from '../../state/ui';
import { preferences } from '../../state/preferences';
import { authState, lockJournal } from '../../state/auth';
import { registerKeyboardShortcuts } from '../../lib/keyboard-shortcuts';
import { isEscapeClaimed } from '../../lib/escape-claim';
import { onboardingMode, minimizeOnboarding } from '../../state/onboarding';

const log = createLogger('MainLayout');

export default function MainLayout() {
  const [entryHost, setEntryHost] = createSignal<HTMLDivElement>();
  // Store cleanup functions at component level
  const unlisteners: UnlistenFn[] = [];
  let unregisterShortcuts: (() => void) | undefined;

  // Escape events that arrived while a dialog was open. A dialog's own Escape handler
  // closes it during the same dispatch, and Solid's delegated listener on `document` can
  // run before handleGlobalEsc, so reading isAnyOverlayOpen() there is too late. This
  // window capture-phase listener runs before every handler and records the state.
  const escWhileOverlayOpen = new WeakSet<KeyboardEvent>();
  const recordOverlayOnEsc = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && isAnyOverlayOpen()) escWhileOverlayOpen.add(e);
  };

  const handleGlobalEsc = (e: KeyboardEvent) => {
    if (e.key !== 'Escape') return;
    // An IME uses Escape to cancel composition, and a non-modal popup (e.g. the tag
    // dropdown) claims the Escape it already handled. defaultPrevented is not usable:
    // ProseMirror sets it on every Escape in the editor body.
    if (e.isComposing || isEscapeClaimed(e)) return;
    if (onboardingMode() === 'tour') {
      minimizeOnboarding();
      return;
    }
    if (onboardingMode() === 'minimized') return;
    // Never fire when any dialog is or was open at keydown — they handle their own Escape
    if (escWhileOverlayOpen.has(e) || isAnyOverlayOpen()) return;
    const action = preferences().escAction;
    if (action === 'quit') {
      getCurrentWindow()
        .close()
        .catch((err) => log.error('Failed to close window:', err));
    } else if (action === 'lock' && authState() === 'unlocked') {
      // MainLayout stays mounted during 'locking' (the lock animation), so key repeat
      // would call lockJournal() again without the 'unlocked' check.
      void lockJournal().catch((err) => log.error('Failed to lock journal:', err));
    }
  };

  onSettled(() => {
    let disposed = false;
    window.addEventListener('keydown', recordOverlayOnEsc, true);
    document.addEventListener('keydown', handleGlobalEsc);
    unregisterShortcuts = registerKeyboardShortcuts();

    // Preferences is the only remaining native menu item (TODO-0065) — every other
    // action moved into the webview, so this is the last `menu-*` listener.
    void listen('menu-preferences', () => {
      setIsPreferencesOpen(true);
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      })
      .catch((error: unknown) => log.error('Failed to register menu listener:', error));
    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
      window.removeEventListener('keydown', recordOverlayOnEsc, true);
      document.removeEventListener('keydown', handleGlobalEsc);
      unregisterShortcuts?.();
    };
  });

  const handleImportComplete = () => {
    void refreshEntryMembership();
    executeEntriesAddedCallbacks().catch((err) =>
      log.error('Failed to show the imported entries:', err),
    );
    // An import can create tags.
    loadAllTags().catch((err) => log.error('Failed to load tags:', err));
  };

  return (
    <div class="flex h-full overflow-hidden bg-secondary">
      {/* Backdrop that fades out on mount — creates the blur-dissolve unlock animation */}
      <div class="unlock-backdrop" aria-hidden="true" />

      {/* Sidebar */}
      <Sidebar
        entryRef={setEntryHost}
        isCollapsed={isSidebarCollapsed()}
        onClose={() => setIsSidebarCollapsed(true)}
      />

      {/* Main content area */}
      <div class="flex min-w-0 flex-1 flex-col">
        {/* Header */}
        <Header showMenu onMenuClick={() => setIsSidebarCollapsed(!isSidebarCollapsed())} />

        {/* Main panel: editor or timeline list */}
        <main class="flex-1 overflow-hidden" inert={editorDraining()}>
          <Show when={editorSession()} keyed>
            {(_session) => (
              <Show
                when={mainView() === 'timeline'}
                fallback={<EditorPanel entryHost={entryHost()} />}
              >
                <Timeline />
              </Show>
            )}
          </Show>
        </main>
      </div>

      {/* Overlays */}
      <GoToDateOverlay />
      <PreferencesOverlay
        isOpen={isPreferencesOpen()}
        onClose={() => setIsPreferencesOpen(false)}
      />
      <StatsOverlay isOpen={isStatsOpen()} onClose={() => setIsStatsOpen(false)} />
      <ImportOverlay
        isOpen={isImportOpen()}
        onClose={() => setIsImportOpen(false)}
        onImportComplete={handleImportComplete}
      />
      <ExportOverlay isOpen={isExportOpen()} onClose={() => setIsExportOpen(false)} />
      <NotificationsOverlay />
      <ProjectSupportOverlay />
      <TagManager isOpen={isTagManagerOpen()} onClose={() => setIsTagManagerOpen(false)} />
      <OnboardingTour />
      <SearchOverlay />
      <ConfirmDialog />
    </div>
  );
}
