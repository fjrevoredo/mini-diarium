import { createSignal, createEffect, Show } from 'solid-js';
import { Dialog } from '../../ui/Dialog';
import { X } from '@lucide/solid';
import { authState } from '../../../state/auth';
import { useI18n } from '../../../i18n';
import type { Tab } from './shared';
import PreferencesGeneralTab from './PreferencesGeneralTab';
import PreferencesWritingTab from './PreferencesWritingTab';
import PreferencesSecurityTab from './PreferencesSecurityTab';
import PreferencesDataTab from './PreferencesDataTab';
import PreferencesPluginsTab from './PreferencesPluginsTab';
import PreferencesBackupsTab from './PreferencesBackupsTab';
import PreferencesAdvancedTab from './PreferencesAdvancedTab';

interface PreferencesOverlayProps {
  isOpen: boolean;
  onClose: () => void;
}

export default function PreferencesOverlay(props: PreferencesOverlayProps) {
  const t = useI18n();
  const [activeTab, setActiveTab] = createSignal<Tab>('general');

  // Reactive accessor passed to child tabs via TabProps.isOpen so their
  // createEffect re-runs on overlay re-open without a mirror signal.
  const isOpenAccessor = () => props.isOpen;

  // Reset to General whenever the dialog opens.
  createEffect(
    () => props.isOpen,
    (isOpen) => {
      if (isOpen) setActiveTab('general');
    },
  );

  const isUnlocked = () => authState() === 'unlocked';

  // Force-select an allowed tab when the journal transitions to locked while open.
  createEffect(
    () => ({ unlocked: isUnlocked(), tab: activeTab() }),
    ({ unlocked, tab }) => {
      if (
        !unlocked &&
        (tab === 'writing' || tab === 'security' || tab === 'backups' || tab === 'advanced')
      ) {
        setActiveTab('general');
      }
    },
  );

  const handleOpenChange = (open: boolean) => {
    if (!open) props.onClose();
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') props.onClose();
  };

  const tabClass = (tab: Tab) =>
    activeTab() === tab
      ? 'w-full text-left px-3 py-2 text-sm font-medium rounded-md bg-active text-primary'
      : 'w-full text-left px-3 py-2 text-sm font-medium rounded-md text-secondary hover:bg-hover hover:text-primary';

  // Vertical tablist keyboard nav (ArrowUp/Down per ARIA vertical orientation)
  const handleTabListKeyDown = (e: KeyboardEvent) => {
    if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    const tabs: Tab[] = [
      'general',
      ...(isUnlocked() ? (['writing', 'security'] as Tab[]) : []),
      'data',
      'plugins',
      ...(isUnlocked() ? (['backups', 'advanced'] as Tab[]) : []),
    ];
    const currentIndex = tabs.indexOf(activeTab());
    let nextIndex = currentIndex;
    if (e.key === 'ArrowDown') nextIndex = (currentIndex + 1) % tabs.length;
    if (e.key === 'ArrowUp') nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    if (e.key === 'Home') nextIndex = 0;
    if (e.key === 'End') nextIndex = tabs.length - 1;
    setActiveTab(tabs[nextIndex]);
    requestAnimationFrame(() => {
      const btn = document.querySelector<HTMLButtonElement>(`#pref-tab-${tabs[nextIndex]}`);
      btn?.focus();
    });
  };

  return (
    <Dialog open={props.isOpen} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay
          class="fixed inset-0 z-50"
          style={{ 'background-color': 'var(--overlay-bg)' }}
        />
        <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
          <Dialog.Content
            data-testid="preferences-overlay"
            class="data-[expanded]:animate-in data-[closed]:animate-out data-[closed]:fade-out-0 data-[expanded]:fade-in-0 data-[closed]:zoom-out-95 data-[expanded]:zoom-in-95 relative max-w-2xl w-full rounded-lg p-8 bg-primary lg:max-w-4xl sm:max-w-3xl"
            style={{ 'box-shadow': 'var(--shadow-lg)' }}
            onKeyDown={handleKeyDown}
          >
            <Dialog.Title class="mb-6 text-lg font-semibold text-primary">
              {t('prefs.title')}
            </Dialog.Title>
            <Dialog.Description class="sr-only">{t('prefs.srDescription')}</Dialog.Description>
            {/* Main content: sidebar tabs + pane */}
            <div class="min-h-0 flex flex-row pb-6">
              {/* Tab sidebar */}
              <nav
                role="tablist"
                aria-label={t('prefs.sectionsAria')}
                aria-orientation="vertical"
                class="w-36 shrink-0 border-r pr-2 border-primary space-y-1"
                onKeyDown={handleTabListKeyDown}
              >
                <button
                  id="pref-tab-general"
                  type="button"
                  role="tab"
                  aria-selected={activeTab() === 'general' ? 'true' : 'false'}
                  aria-controls="pref-panel-general"
                  tabindex={activeTab() === 'general' ? 0 : -1}
                  onClick={() => setActiveTab('general')}
                  class={tabClass('general')}
                >
                  {t('prefs.tabGeneral')}
                </button>

                <Show
                  when={isUnlocked()}
                  fallback={
                    <button
                      id="pref-tab-writing"
                      type="button"
                      role="tab"
                      disabled
                      aria-selected="false"
                      aria-controls="pref-panel-writing"
                      tabindex={-1}
                      class="w-full cursor-not-allowed select-none rounded-md px-3 py-2 text-left text-sm font-medium opacity-50 text-tertiary"
                    >
                      {t('prefs.tabWriting')}
                    </button>
                  }
                >
                  <button
                    id="pref-tab-writing"
                    type="button"
                    role="tab"
                    aria-selected={activeTab() === 'writing' ? 'true' : 'false'}
                    aria-controls="pref-panel-writing"
                    tabindex={activeTab() === 'writing' ? 0 : -1}
                    onClick={() => setActiveTab('writing')}
                    class={tabClass('writing')}
                  >
                    {t('prefs.tabWriting')}
                  </button>
                </Show>

                <Show
                  when={isUnlocked()}
                  fallback={
                    <button
                      id="pref-tab-security"
                      type="button"
                      role="tab"
                      disabled
                      aria-selected="false"
                      aria-controls="pref-panel-security"
                      tabindex={-1}
                      class="w-full cursor-not-allowed select-none rounded-md px-3 py-2 text-left text-sm font-medium opacity-50 text-tertiary"
                    >
                      {t('prefs.tabSecurity')}
                    </button>
                  }
                >
                  <button
                    id="pref-tab-security"
                    type="button"
                    role="tab"
                    aria-selected={activeTab() === 'security' ? 'true' : 'false'}
                    aria-controls="pref-panel-security"
                    tabindex={activeTab() === 'security' ? 0 : -1}
                    onClick={() => setActiveTab('security')}
                    class={tabClass('security')}
                  >
                    {t('prefs.tabSecurity')}
                  </button>
                </Show>

                <button
                  id="pref-tab-data"
                  type="button"
                  role="tab"
                  aria-selected={activeTab() === 'data' ? 'true' : 'false'}
                  aria-controls="pref-panel-data"
                  tabindex={activeTab() === 'data' ? 0 : -1}
                  onClick={() => setActiveTab('data')}
                  class={tabClass('data')}
                >
                  {t('prefs.tabData')}
                </button>

                <button
                  id="pref-tab-plugins"
                  type="button"
                  role="tab"
                  aria-selected={activeTab() === 'plugins' ? 'true' : 'false'}
                  aria-controls="pref-panel-plugins"
                  tabindex={activeTab() === 'plugins' ? 0 : -1}
                  onClick={() => setActiveTab('plugins')}
                  class={tabClass('plugins')}
                >
                  {t('prefs.tabPlugins')}
                </button>

                <Show when={isUnlocked()}>
                  <button
                    id="pref-tab-backups"
                    type="button"
                    role="tab"
                    aria-selected={activeTab() === 'backups' ? 'true' : 'false'}
                    aria-controls="pref-panel-backups"
                    tabindex={activeTab() === 'backups' ? 0 : -1}
                    onClick={() => setActiveTab('backups')}
                    class={tabClass('backups')}
                  >
                    {t('prefs.tabBackups')}
                  </button>
                </Show>

                <Show when={isUnlocked()}>
                  <button
                    id="pref-tab-advanced"
                    type="button"
                    role="tab"
                    aria-selected={activeTab() === 'advanced' ? 'true' : 'false'}
                    aria-controls="pref-panel-advanced"
                    tabindex={activeTab() === 'advanced' ? 0 : -1}
                    onClick={() => setActiveTab('advanced')}
                    class={tabClass('advanced')}
                  >
                    {t('prefs.tabAdvanced')}
                  </button>
                </Show>
              </nav>

              <div class="max-h-[55vh] flex-1 overflow-y-auto px-6 lg:max-h-[75vh] md:max-h-[70vh] sm:max-h-[65vh]">
                <div hidden={activeTab() !== 'general'}>
                  <PreferencesGeneralTab isOpen={isOpenAccessor} onClose={props.onClose} />
                </div>
                <Show when={isUnlocked()}>
                  <div hidden={activeTab() !== 'writing'}>
                    <PreferencesWritingTab isOpen={isOpenAccessor} onClose={props.onClose} />
                  </div>
                  <div hidden={activeTab() !== 'security'}>
                    <PreferencesSecurityTab
                      isOpen={isOpenAccessor}
                      onClose={props.onClose}
                      onReviewBackups={() => setActiveTab('backups')}
                    />
                  </div>
                </Show>
                <div hidden={activeTab() !== 'data'}>
                  <PreferencesDataTab isOpen={isOpenAccessor} onClose={props.onClose} />
                </div>
                <div hidden={activeTab() !== 'plugins'}>
                  <PreferencesPluginsTab
                    isOpen={() => isOpenAccessor() && activeTab() === 'plugins'}
                    onClose={props.onClose}
                  />
                </div>
                <Show when={isUnlocked()}>
                  <div hidden={activeTab() !== 'backups'}>
                    {/* Panels are rendered but hidden, so this tab gets a narrowed
                        "is showing" accessor rather than the overlay's: its load reads the
                        backups directory, and there is no reason to touch the disk every
                        time someone opens Preferences to change the theme. */}
                    <PreferencesBackupsTab
                      isOpen={() => isOpenAccessor() && activeTab() === 'backups'}
                      onClose={props.onClose}
                    />
                  </div>
                  <div hidden={activeTab() !== 'advanced'}>
                    <PreferencesAdvancedTab isOpen={isOpenAccessor} onClose={props.onClose} />
                  </div>
                </Show>
              </div>
            </div>

            <Dialog.CloseButton class="absolute right-5 top-5 rounded-md p-1 transition-colors text-tertiary focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-inset hover:bg-hover hover:text-secondary">
              <span class="sr-only">{t('common.close')}</span>
              <X size={20} />
            </Dialog.CloseButton>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
