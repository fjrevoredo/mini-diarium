import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { fireEvent } from '../../../test/fire-event';
import { renderWithI18n } from '../../../test/i18n-test-utils';
import { createSignal } from 'solid-js';
import * as prefState from '../../../state/preferences';
import { DEFAULT_TOOLBAR_ITEMS } from '../../../state/preferences';
import { formatDate, getTodayString } from '../../../lib/dates';
import { setLocale } from '../../../i18n';
import PreferencesWritingTab from './PreferencesWritingTab';

const {
  mockGetSpellcheckStatus,
  mockListBundledFonts,
  mockListCustomFonts,
  mockOpenUrlSuppressingFocusLoss,
} = vi.hoisted(() => ({
  mockGetSpellcheckStatus:
    vi.fn<() => Promise<import('../../../lib/tauri').SpellcheckStatus | null>>(),
  mockListBundledFonts: vi.fn<() => Promise<string[]>>(),
  mockListCustomFonts: vi.fn<() => Promise<import('../../../lib/tauri').CustomFontSummary[]>>(),
  mockOpenUrlSuppressingFocusLoss: vi.fn<(url: string) => void>(),
}));

vi.mock('../../../lib/tauri', async () => {
  const actual = await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri');
  return {
    ...actual,
    getSpellcheckStatus: mockGetSpellcheckStatus,
    listBundledFonts: mockListBundledFonts,
    listCustomFonts: mockListCustomFonts,
  };
});

vi.mock('../../../lib/dialog', () => ({
  openUrlSuppressingFocusLoss: mockOpenUrlSuppressingFocusLoss,
}));

describe('PreferencesWritingTab', () => {
  function renderTab() {
    const [isOpen] = createSignal(true);
    return renderWithI18n(() => <PreferencesWritingTab isOpen={isOpen} onClose={vi.fn()} />);
  }

  beforeEach(() => {
    localStorage.clear();
    vi.clearAllMocks();
    mockListCustomFonts.mockResolvedValue([]);
    mockGetSpellcheckStatus.mockResolvedValue(null);
    prefState.setPreferences({
      hideTitles: false,
      editorFontFamily: null,
      toolbarItems: DEFAULT_TOOLBAR_ITEMS.map((item) => ({ ...item })),
      timelineDateFormat: 'full',
      showTimelinePreview: true,
      showTimelineTags: false,
    });
  });

  afterEach(() => {
    localStorage.clear();
    setLocale('en');
  });

  it('renders System Default only when no bundled fonts are available', async () => {
    mockListBundledFonts.mockResolvedValue([]);
    renderTab();

    await waitFor(() => {
      expect(screen.getByTestId('editor-font-family-select')).not.toBeDisabled();
    });

    const select = screen.getByTestId('editor-font-family-select') as HTMLSelectElement;
    expect(select.options).toHaveLength(1);
    expect(select.options[0].textContent).toBe('System Default');
  });

  it('selecting a bundled font persists immediately', async () => {
    const spy = vi.spyOn(prefState, 'setPreferences');
    mockListBundledFonts.mockResolvedValue(['FiraMono']);
    renderTab();

    await waitFor(() => {
      expect(screen.getByTestId('editor-font-family-select')).not.toBeDisabled();
    });

    const select = screen.getByTestId('editor-font-family-select') as HTMLSelectElement;
    fireEvent.change(select, { target: { value: 'FiraMono' } });

    expect(select.value).toBe('FiraMono');
    expect(spy).toHaveBeenCalledWith(expect.objectContaining({ editorFontFamily: 'FiraMono' }));
  });

  it('toggling hide titles persists immediately', () => {
    const spy = vi.spyOn(prefState, 'setPreferences');
    renderTab();

    const checkbox = screen.getByLabelText(/hide entry titles/i);
    fireEvent.click(checkbox);

    expect(spy).toHaveBeenCalledWith(expect.objectContaining({ hideTitles: true }));
  });

  it('warns when the active Linux dictionary is unavailable', async () => {
    mockGetSpellcheckStatus.mockResolvedValue({
      language: 'es_ES',
      dictionaryAvailable: false,
      isFlatpak: false,
    });

    renderTab();

    expect(
      await screen.findByText(/spell check needs the English language pack/i),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /open the spell-check setup guide/i }));
    expect(mockOpenUrlSuppressingFocusLoss).toHaveBeenCalledWith(
      'https://fenmark.app/docs/preferences/#spell-check-on-linux',
    );
  });

  it('does not warn when the active Linux dictionary is available', async () => {
    mockGetSpellcheckStatus.mockResolvedValue({
      language: 'es_ES',
      dictionaryAvailable: true,
      isFlatpak: false,
    });

    renderTab();

    await waitFor(() => {
      expect(mockGetSpellcheckStatus).toHaveBeenCalledWith('en');
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('tells Flatpak users to repair a missing bundled dictionary', async () => {
    mockGetSpellcheckStatus.mockResolvedValue({
      language: 'es_ES',
      dictionaryAvailable: false,
      isFlatpak: true,
    });

    renderTab();

    expect(
      await screen.findByText(/spell check should be included with Fenmark/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: /open the spell-check setup guide/i }),
    ).toBeInTheDocument();
  });

  it('explains the Chinese Flatpak dictionary exception without repair advice', async () => {
    setLocale('zh-CN');
    mockGetSpellcheckStatus.mockResolvedValue({
      language: 'zh_CN',
      dictionaryAvailable: false,
      isFlatpak: true,
    });

    renderTab();

    expect(await screen.findByText(/Flatpak 版不包含中文拼写检查词典/)).toBeInTheDocument();
    expect(screen.queryByText(/拼写检查应包含在 Fenmark 中/)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /打开拼写检查设置指南/ })).toBeInTheDocument();
  });

  it.each([false, true])(
    'explains a missing Japanese dictionary (Flatpak: %s)',
    async (isFlatpak) => {
      setLocale('ja');
      mockGetSpellcheckStatus.mockResolvedValue({
        language: 'ja_JP',
        dictionaryAvailable: false,
        isFlatpak,
      });
      renderTab();
      expect(
        await screen.findByText(/日本語のスペルチェック辞書は見つかりません/),
      ).toBeInTheDocument();
      expect(screen.queryByText(/再インストールしてください/)).not.toBeInTheDocument();
    },
  );

  it('does not warn when a Japanese dictionary is available', async () => {
    setLocale('ja');
    mockGetSpellcheckStatus.mockResolvedValue({
      language: 'ja_JP',
      dictionaryAvailable: true,
      isFlatpak: true,
    });
    renderTab();
    await waitFor(() => expect(mockGetSpellcheckStatus).toHaveBeenCalled());
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('changing the timeline date format persists immediately', () => {
    renderTab();

    const select = screen.getByLabelText(/date format/i) as HTMLSelectElement;
    fireEvent.change(select, { target: { value: 'medium' } });

    expect(select.value).toBe('medium');
    const stored = JSON.parse(localStorage.getItem('preferences') ?? '{}') as prefState.Preferences;
    expect(stored.timelineDateFormat).toBe('medium');
  });

  it('labels each timeline date format option with a live example', () => {
    renderTab();

    const select = screen.getByLabelText(/date format/i) as HTMLSelectElement;
    const isoOption = [...select.options].find((o) => o.value === 'iso');
    expect(isoOption?.textContent).toContain('—');
    expect(isoOption?.textContent).toContain(getTodayString());

    const fullOption = [...select.options].find((o) => o.value === 'full');
    expect(fullOption?.textContent).toContain(formatDate(getTodayString(), 'en'));
  });

  it('toggling the timeline preview persists immediately', () => {
    renderTab();

    fireEvent.click(screen.getByLabelText(/show entry preview/i));

    const stored = JSON.parse(localStorage.getItem('preferences') ?? '{}') as prefState.Preferences;
    expect(stored.showTimelinePreview).toBe(false);
  });

  it('toggling the timeline tags persists immediately', () => {
    renderTab();

    const checkbox = screen.getByLabelText(/show tags/i) as HTMLInputElement;
    expect(checkbox.checked).toBe(false);
    fireEvent.click(checkbox);

    const stored = JSON.parse(localStorage.getItem('preferences') ?? '{}') as prefState.Preferences;
    expect(stored.showTimelineTags).toBe(true);
  });

  it('select none persists a disabled toolbar-items list immediately', () => {
    const spy = vi.spyOn(prefState, 'setPreferences');
    renderTab();

    fireEvent.click(screen.getByRole('button', { name: /select none/i }));

    const latestCall = spy.mock.calls[spy.mock.calls.length - 1]?.[0] as
      Partial<prefState.Preferences> | undefined;
    expect(latestCall?.toolbarItems).toBeDefined();
    expect(latestCall?.toolbarItems?.every((item) => item.enabled === false)).toBe(true);
  });
});
