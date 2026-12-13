import { afterEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { fireEvent } from '../../../test/fire-event';
import { renderWithI18n } from '../../../test/i18n-test-utils';
import * as authModule from '../../../state/auth';

const mocks = vi.hoisted(() => ({
  listBundledFonts: vi.fn(),
  listCustomFonts: vi.fn(),
  getSpellcheckStatus: vi.fn(),
}));

vi.mock('../../../lib/tauri', async () => ({
  ...(await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri')),
  ...mocks,
}));
// Keep the real Writing tab. The other tabs are not part of this failure path.
vi.mock('./PreferencesGeneralTab', () => ({ default: () => null }));
vi.mock('./PreferencesSecurityTab', () => ({ default: () => null }));
vi.mock('./PreferencesDataTab', () => ({ default: () => null }));
vi.mock('./PreferencesBackupsTab', () => ({ default: () => null }));
vi.mock('./PreferencesAdvancedTab', () => ({ default: () => null }));

import PreferencesOverlay from './PreferencesOverlay';

describe('PreferencesOverlay when Writing tab data cannot load', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  // An error that reaches Solid's scheduler without a boundary stops every later update.
  it('keeps the tabs working', async () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.spyOn(authModule, 'authState').mockReturnValue('unlocked');
    mocks.listBundledFonts.mockRejectedValue("Cannot read fonts directory '/missing'");
    mocks.listCustomFonts.mockRejectedValue('Cannot list fonts');
    mocks.getSpellcheckStatus.mockRejectedValue('Cannot read status');

    renderWithI18n(() => <PreferencesOverlay isOpen={true} onClose={vi.fn()} />);
    await waitFor(() => expect(consoleError).toHaveBeenCalled());

    fireEvent.click(screen.getByRole('tab', { name: 'Backups' }));
    await waitFor(() =>
      expect(screen.getByRole('tab', { name: 'Backups' })).toHaveAttribute('aria-selected', 'true'),
    );
    expect(screen.getByTestId('editor-font-family-select')).not.toBeDisabled();
  });
});
