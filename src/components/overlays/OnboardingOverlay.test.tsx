import { describe, it, expect, vi, afterEach } from 'vitest';
import { screen } from '@solidjs/testing-library';
import { fireEvent } from '../../test/fire-event';
import { renderWithI18n } from '../../test/i18n-test-utils';

import * as dialog from '../../lib/dialog';
import { dismissOnboarding, startOnboarding } from '../../state/onboarding';
import OnboardingOverlay from './OnboardingOverlay';

describe('OnboardingOverlay', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    dismissOnboarding();
  });

  it('opens the documentation link of the last step through the focus-loss guard', async () => {
    const openUrl = vi.spyOn(dialog, 'openUrlSuppressingFocusLoss').mockReturnValue(undefined);
    startOnboarding();
    renderWithI18n(() => <OnboardingOverlay />);

    while (screen.getByTestId('onboarding-next-btn').textContent === 'Next') {
      fireEvent.click(screen.getByTestId('onboarding-next-btn'));
    }
    fireEvent.click(await screen.findByRole('button', { name: 'Open Docs' }));

    expect(openUrl).toHaveBeenCalledExactlyOnceWith('https://fenmark.app/docs/');
  });
});
