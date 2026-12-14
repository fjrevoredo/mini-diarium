import { describe, it, expect, beforeEach, vi } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { renderWithI18n } from '../../test/i18n-test-utils';
import { isFeedbackOpen, resetUiState, setIsFeedbackOpen } from '../../state/ui';
import FeedbackOverlay from '../overlays/FeedbackOverlay';
import HeaderMoreMenu from './HeaderMoreMenu';

// The feature-flag gate that hides the whole ⋮ menu lives at the Header call site
// (see Header.test.tsx). This component is flag-agnostic: whenever it renders, it
// shows all five items. This test verifies that full set.

describe('HeaderMoreMenu', () => {
  beforeEach(() => {
    resetUiState();
  });

  it('shows Preferences, Statistics, Import, Export, and Send feedback when opened', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => <HeaderMoreMenu />);

    await user.click(screen.getByTestId('header-more-menu-trigger'));

    await waitFor(() => screen.getByTestId('header-more-menu-preferences-item'));
    expect(screen.getByTestId('header-more-menu-preferences-item')).toBeInTheDocument();
    expect(screen.getByTestId('header-more-menu-statistics-item')).toBeInTheDocument();
    expect(screen.getByTestId('header-more-menu-import-item')).toBeInTheDocument();
    expect(screen.getByTestId('header-more-menu-export-item')).toBeInTheDocument();
    expect(screen.getByTestId('header-more-menu-feedback-item')).toBeInTheDocument();
  });

  it('selecting Send feedback opens the Feedback dialog', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => <HeaderMoreMenu />);

    await user.click(screen.getByTestId('header-more-menu-trigger'));
    await waitFor(() => screen.getByTestId('header-more-menu-feedback-item'));
    await user.click(screen.getByTestId('header-more-menu-feedback-item'));

    expect(isFeedbackOpen()).toBe(true);
  });

  it('leaves focus inside the dialog that a menu item opens', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => (
      <>
        <HeaderMoreMenu />
        <FeedbackOverlay isOpen={isFeedbackOpen()} onClose={() => setIsFeedbackOpen(false)} />
      </>
    ));

    await user.click(screen.getByTestId('header-more-menu-trigger'));
    await user.click(await screen.findByTestId('header-more-menu-feedback-item'));
    const dialog = await screen.findByRole('dialog');

    // The menu returns focus, and the dialog takes it, some animation frames after the click.
    await new Promise((resolve) => setTimeout(resolve, 200));

    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });

  it('cancels delayed opening focus after a field takes focus', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => (
      <>
        <HeaderMoreMenu />
        <input aria-label="New field" />
      </>
    ));
    const trigger = screen.getByTestId('header-more-menu-trigger');
    await user.click(trigger);
    const menu = await screen.findByTestId('header-more-menu-content');
    const input = screen.getByLabelText('New field');
    input.focus();
    const opening = new CustomEvent('focusTrap.initialFocus', { cancelable: true });
    menu.dispatchEvent(opening);
    expect(opening.defaultPrevented).toBe(true);
    expect(input).toHaveFocus();
  });

  it('does not take focus from a field that the user already uses', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => (
      <>
        <HeaderMoreMenu />
        <input aria-label="Other field" />
      </>
    ));
    const onFocusOut = vi.fn();

    await user.click(screen.getByTestId('header-more-menu-trigger'));
    await user.click(await screen.findByTestId('header-more-menu-feedback-item'));
    const input = screen.getByLabelText('Other field');
    input.focus();
    input.addEventListener('focusout', onFocusOut);
    await new Promise((resolve) => setTimeout(resolve, 200));

    expect(input).toHaveFocus();
    expect(onFocusOut).not.toHaveBeenCalled();
  });

  it('returns focus to the trigger when the menu closes without a selection', async () => {
    const user = userEvent.setup();
    renderWithI18n(() => <HeaderMoreMenu />);

    const trigger = screen.getByTestId('header-more-menu-trigger');
    await user.click(trigger);
    await screen.findByTestId('header-more-menu-content');
    await user.keyboard('{Escape}');

    await waitFor(() => expect(trigger).toHaveFocus());
  });
});
