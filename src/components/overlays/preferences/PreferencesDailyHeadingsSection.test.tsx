import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor } from '@solidjs/testing-library';
import { fireEvent } from '../../../test/fire-event';
import { renderWithI18n } from '../../../test/i18n-test-utils';
import { loadDailyHeadings, resetTemplatesState } from '../../../state/templates';
import PreferencesDailyHeadingsSection from './PreferencesDailyHeadingsSection';

const mocks = vi.hoisted(() => ({
  session: null as unknown as (value: string | null) => void,
  getDailyHeadings: vi.fn<() => Promise<string[]>>(),
  setDailyHeadings:
    vi.fn<(session: string, headings: readonly string[]) => Promise<readonly string[]>>(),
}));

vi.mock('../../../lib/tauri', async () => ({
  ...(await vi.importActual<typeof import('../../../lib/tauri')>('../../../lib/tauri')),
  getDailyHeadings: mocks.getDailyHeadings,
  setDailyHeadings: mocks.setDailyHeadings,
}));

vi.mock('../../../state/editorSession', async () => {
  const { createImmediateValue } = await vi.importActual<
    typeof import('../../../lib/createImmediateValue')
  >('../../../lib/createImmediateValue');
  const [editorSession, setSession] = createImmediateValue<string | null>(null);
  mocks.session = setSession;
  return { editorSession };
});

const inputs = () => screen.queryAllByTestId('daily-headings-input') as HTMLInputElement[];
const texts = () => inputs().map((input) => input.value);
const lastSave = () => mocks.setDailyHeadings.mock.lastCall;

function type(input: HTMLInputElement, value: string) {
  input.value = value;
  fireEvent.input(input);
}

async function renderSection(headings: string[]) {
  mocks.getDailyHeadings.mockResolvedValue(headings);
  await loadDailyHeadings();
  const result = renderWithI18n(() => <PreferencesDailyHeadingsSection />);
  await waitFor(() => expect(texts()).toEqual(headings));
  return result;
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.session('session-a');
  mocks.setDailyHeadings.mockImplementation((_session, headings) => Promise.resolve(headings));
});

afterEach(() => {
  resetTemplatesState();
  mocks.session(null);
});

describe('PreferencesDailyHeadingsSection', () => {
  it('adds a heading, and keeps an empty new row local', async () => {
    await renderSection(['Private']);
    fireEvent.click(screen.getByTestId('daily-headings-add'));
    await waitFor(() => expect(inputs()).toHaveLength(2));
    await waitFor(() => expect(inputs()[1]).toHaveFocus());

    fireEvent.change(inputs()[1]);
    expect(mocks.setDailyHeadings).not.toHaveBeenCalled();

    type(inputs()[1], '  Health\t\u20282 ');
    fireEvent.change(inputs()[1]);
    await waitFor(() => expect(lastSave()).toEqual(['session-a', ['Private', 'Health 2']]));
    expect(screen.getByText('Ctrl+2')).toBeInTheDocument();
  });

  it('saves an edit once, with Enter and the blur after it', async () => {
    await renderSection(['Private']);
    type(inputs()[0], 'Work');
    fireEvent.keyDown(inputs()[0], { key: 'Enter' });
    fireEvent.change(inputs()[0]);
    await waitFor(() => expect(lastSave()).toEqual(['session-a', ['Work']]));
    expect(mocks.setDailyHeadings).toHaveBeenCalledTimes(1);
  });

  it('does not save on the Enter key that ends an IME composition', async () => {
    await renderSection(['Private']);
    type(inputs()[0], '健康');
    fireEvent.keyDown(inputs()[0], { key: 'Enter', isComposing: true });
    expect(mocks.setDailyHeadings).not.toHaveBeenCalled();
  });

  it('removes a heading', async () => {
    await renderSection(['Private', 'Health']);
    fireEvent.click(screen.getByLabelText('Remove heading 1'));
    await waitFor(() => expect(texts()).toEqual(['Health']));
    await waitFor(() => expect(lastSave()).toEqual(['session-a', ['Health']]));
  });

  it('reorders the headings', async () => {
    await renderSection(['A', 'B', 'C']);
    expect(screen.getByLabelText('Move heading 1 up')).toBeDisabled();
    expect(screen.getByLabelText('Move heading 3 down')).toBeDisabled();

    fireEvent.click(screen.getByLabelText('Move heading 3 up'));
    await waitFor(() => expect(texts()).toEqual(['A', 'C', 'B']));
    fireEvent.click(screen.getByLabelText('Move heading 1 down'));
    await waitFor(() => expect(texts()).toEqual(['C', 'A', 'B']));
    await waitFor(() => expect(lastSave()).toEqual(['session-a', ['C', 'A', 'B']]));
  });

  it('limits the number and the length of the headings', async () => {
    await renderSection(Array.from({ length: 19 }, (_, i) => `H${i}`));
    const add = screen.getByTestId('daily-headings-add');
    expect(add).toBeEnabled();
    expect(inputs()[0]).toHaveAttribute('maxlength', '200');
    fireEvent.click(add);
    await waitFor(() => expect(add).toBeDisabled());
  });

  it('shows a failed save, keeps the text, and tries again', async () => {
    await renderSection(['Private']);
    mocks.setDailyHeadings.mockRejectedValueOnce('Failed to save daily headings: disk I/O error');
    type(inputs()[0], 'Work');
    fireEvent.change(inputs()[0]);
    const alert = await waitFor(() => screen.getByRole('alert'));
    expect(alert.textContent).not.toContain('disk I/O');
    expect(texts()).toEqual(['Work']);

    fireEvent.change(inputs()[0]);
    await waitFor(() => expect(mocks.setDailyHeadings).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });

  it('saves an uncommitted text when the dialog closes', async () => {
    const { unmount } = await renderSection(['Private']);
    type(inputs()[0], 'Work');
    unmount();
    await waitFor(() => expect(lastSave()).toEqual(['session-a', ['Work']]));
  });

  it.each([
    ['a lock', null],
    ['a journal switch', 'session-b'],
  ])('does not save an uncommitted text after %s', async (_name, session) => {
    const { unmount } = await renderSection(['Private']);
    type(inputs()[0], 'Work');
    mocks.session(session);
    await waitFor(() => expect(texts()).not.toContain('Work'));
    unmount();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.setDailyHeadings).not.toHaveBeenCalled();
  });

  it('cannot change a list that did not load', async () => {
    mocks.getDailyHeadings.mockRejectedValue(new Error('unreadable'));
    renderWithI18n(() => <PreferencesDailyHeadingsSection />);
    await waitFor(() => expect(screen.getByRole('alert')).toBeInTheDocument());
    expect(screen.queryByTestId('daily-headings-add')).toBeNull();
  });
});
