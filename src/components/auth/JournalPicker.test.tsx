import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, fireEvent } from '@solidjs/testing-library';
import { renderWithI18n } from '../../test/i18n-test-utils';
import { createSignal, flush } from 'solid-js';
import type { JournalConfig } from '../../lib/tauri';

// ── Mocks ──────────────────────────────────────────────────────────────────────

const [journals, setJournals] = createSignal<JournalConfig[]>([]);
const [activeJournalId] = createSignal<string | null>(null);
const [authError, setAuthError] = createSignal<string | null>(null);
const [isFlatpak, setIsFlatpak] = createSignal(false);

const mocks = vi.hoisted(() => ({
  switchJournal: vi.fn(),
  addJournal: vi.fn(),
  removeJournal: vi.fn(),
  renameJournal: vi.fn(),
  refreshAuthState: vi.fn(),
  checkJournalPath: vi.fn(),
  getBackupPlaces: vi.fn(),
  getDefaultJournalDir: vi.fn(),
  loadPlatformInfo: vi.fn(),
}));

vi.mock('../../state/journals', () => ({
  get journals() {
    return journals;
  },
  get activeJournalId() {
    return activeJournalId;
  },
  switchJournal: mocks.switchJournal,
  addJournal: mocks.addJournal,
  removeJournal: mocks.removeJournal,
  renameJournal: mocks.renameJournal,
}));

vi.mock('../../state/auth', () => ({
  get error() {
    return authError;
  },
  refreshAuthState: mocks.refreshAuthState,
  resetAuthTransientState: () => setAuthError(null),
}));

vi.mock('../../state/platform', () => ({
  get isFlatpak() {
    return isFlatpak;
  },
  loadPlatformInfo: mocks.loadPlatformInfo,
}));

vi.mock('../../lib/tauri', () => ({
  checkJournalPath: mocks.checkJournalPath,
  getBackupPlaces: mocks.getBackupPlaces,
  getDefaultJournalDir: mocks.getDefaultJournalDir,
}));

// ──────────────────────────────────────────────────────────────────────────────

import JournalPicker from './JournalPicker';

const places = {
  selected: '/drive',
  user: '/drive/fenmark-j1',
  safety: '/app/safety/j1',
  waiting: null as { path: string; count: number } | null,
};

describe('JournalPicker component', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setJournals([]);
    setIsFlatpak(false);
    setAuthError(null);
    flush();
    mocks.switchJournal.mockResolvedValue(undefined);
    mocks.addJournal.mockResolvedValue({
      id: 'new',
      name: 'New',
      path: '/home/testuser/journals/new',
      auto_protected: false,
      require_all_auth: false,
      db_filename: 'diary.db',
    });
    mocks.removeJournal.mockResolvedValue(undefined);
    mocks.getBackupPlaces.mockResolvedValue(places);
    mocks.renameJournal.mockResolvedValue(undefined);
    mocks.refreshAuthState.mockResolvedValue(undefined);
    mocks.checkJournalPath.mockResolvedValue(false);
    mocks.getDefaultJournalDir.mockResolvedValue('/home/testuser/Documents/Mini Diarium');
    mocks.loadPlatformInfo.mockResolvedValue(undefined);
  });

  /** Fills in and submits the non-Flatpak create form after the save dialog resolves. */
  const createJournalNamed = async (name: string) => {
    const dialogMock = await import('@tauri-apps/plugin-dialog');
    vi.mocked(dialogMock.save).mockResolvedValueOnce(
      '/home/testuser/Documents/Mini Diarium/diary.db',
    );
    fireEvent.click(screen.getByText(/create new journal/i));
    await vi.waitFor(() => expect(dialogMock.save).toHaveBeenCalled());

    const nameInput = screen.getByPlaceholderText(/e\.g\. my journal/i);
    fireEvent.input(nameInput, { target: { value: name } });
    fireEvent.click(screen.getByRole('button', { name: /^add$/i }));
  };

  it('shows the Fenmark wordmark as the page heading, with a decorative logo', () => {
    renderWithI18n(() => <JournalPicker />);

    const heading = screen.getByRole('heading', { level: 1, name: 'Fenmark' });
    expect(heading.querySelector('svg[role="img"]')).not.toBeNull();
    expect(screen.getAllByRole('img', { name: 'Fenmark' })).toHaveLength(1);
  });

  it('renders empty state when no journals are configured', () => {
    setJournals([]);
    renderWithI18n(() => <JournalPicker />);

    expect(screen.getByTestId('journal-picker')).toBeInTheDocument();
    expect(screen.getByText(/no journals yet/i)).toBeInTheDocument();
    expect(screen.getByText(/create new journal/i)).toBeInTheDocument();
    expect(screen.getByText(/open existing/i)).toBeInTheDocument();
  });

  it('clears the notice of an earlier screen when the user starts a new action', async () => {
    setAuthError('Some backups were not deleted');
    renderWithI18n(() => <JournalPicker />);
    expect(screen.getByRole('alert')).toHaveTextContent('Some backups were not deleted');
    fireEvent.click(screen.getByText(/open existing/i));
    await vi.waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });

  it('tells the auth state to expect a new file only after a create', async () => {
    renderWithI18n(() => <JournalPicker />);
    await createJournalNamed('New');
    await vi.waitFor(() =>
      expect(mocks.refreshAuthState).toHaveBeenCalledExactlyOnceWith({ expectNew: true }),
    );
  });

  it('opens a journal of the list without expecting a new file', async () => {
    setJournals([
      {
        id: 'j1',
        name: 'One',
        path: '/one',
        auto_protected: false,
        require_all_auth: false,
        db_filename: 'diary.db',
      },
    ]);
    renderWithI18n(() => <JournalPicker />);
    fireEvent.click(screen.getByTestId('journal-open-button'));
    await vi.waitFor(() => expect(mocks.refreshAuthState).toHaveBeenCalledExactlyOnceWith());
  });

  it.each([false, true])(
    'removal sends the explicit safety deletion choice %s',
    async (destroy) => {
      setJournals([
        {
          id: 'j1',
          name: 'Test',
          path: '/tmp/test',
          auto_protected: false,
          require_all_auth: false,
          db_filename: 'test.db',
        },
      ]);
      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/^remove/i));
      const checkbox = await screen.findByRole('checkbox');
      expect(checkbox).not.toBeChecked();
      if (destroy) {
        fireEvent.click(checkbox);
        flush();
        expect(checkbox).toBeChecked();
      }
      const buttons = screen.getAllByRole('button', { name: /remove/i });
      fireEvent.click(buttons[buttons.length - 1]);
      await vi.waitFor(() => expect(mocks.removeJournal).toHaveBeenCalledWith('j1', destroy, 0));
    },
  );

  const askToRemove = (autoProtected = false) => {
    setJournals([
      {
        id: 'j1',
        name: 'Test',
        path: '/tmp/test',
        auto_protected: autoProtected,
        require_all_auth: false,
        db_filename: 'test.db',
      },
    ]);
    renderWithI18n(() => <JournalPicker />);
    fireEvent.click(screen.getByText(/^remove/i));
  };
  const removeButton = () => screen.getAllByRole('button', { name: /^remove$/i }).slice(-1)[0];

  it('removal of a local-only journal needs a consent to delete its key', async () => {
    askToRemove(true);
    const consent = await screen.findByRole('checkbox', { name: /delete the key/i });
    expect(screen.getByRole('alert')).toHaveTextContent(/saved only with this list entry/i);
    expect(removeButton()).toBeDisabled();

    fireEvent.click(consent);
    flush();
    fireEvent.click(removeButton());
    await vi.waitFor(() => expect(mocks.removeJournal).toHaveBeenCalledWith('j1', false, 0));
  });

  it('asks again for the key consent when the dialog opens again', async () => {
    askToRemove(true);
    fireEvent.click(await screen.findByRole('checkbox', { name: /delete the key/i }));
    flush();
    expect(removeButton()).toBeEnabled();
    fireEvent.click(screen.getByRole('button', { name: /^cancel$/i }));
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    fireEvent.click(removeButton());
    expect(await screen.findByRole('checkbox', { name: /delete the key/i })).not.toBeChecked();
    expect(removeButton()).toBeDisabled();
  });

  it('needs both consents for a local-only journal with waiting backups', async () => {
    mocks.getBackupPlaces.mockResolvedValue({ ...places, waiting: { path: '/w', count: 2 } });
    askToRemove(true);
    fireEvent.click(await screen.findByRole('checkbox', { name: /delete these backups/i }));
    flush();
    expect(removeButton()).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /delete the key/i }));
    flush();
    expect(removeButton()).toBeEnabled();
  });

  it('shows no key warning for a journal without a local key', async () => {
    askToRemove();
    await screen.findByRole('dialog');
    expect(screen.queryByRole('alert')).toBeNull();
    expect(removeButton()).toBeEnabled();
  });

  it('removal of a journal with waiting backups needs an explicit consent', async () => {
    mocks.getBackupPlaces.mockResolvedValue({
      ...places,
      waiting: { path: '/app/user-backups/j1/outbox', count: 3 },
    });
    askToRemove();
    const consent = await screen.findByRole('checkbox', { name: /delete these backups/i });
    expect(screen.getByText(/only on this device: 3\./i)).toBeInTheDocument();
    // The user must be able to find each group of backups that the dialog mentions.
    expect(screen.getAllByTestId('backup-place').map((place) => place.textContent)).toEqual([
      'Location: /drive/fenmark-j1',
      'Location: /app/safety/j1',
      'Location: /app/user-backups/j1/outbox',
    ]);
    expect(consent).not.toBeChecked();
    const confirm = screen.getAllByRole('button', { name: /^remove$/i }).slice(-1)[0];
    expect(confirm).toBeDisabled();
    fireEvent.click(confirm);
    expect(mocks.removeJournal).not.toHaveBeenCalled();

    fireEvent.click(consent);
    flush();
    expect(confirm).toBeEnabled();
    fireEvent.click(confirm);
    await vi.waitFor(() => expect(mocks.removeJournal).toHaveBeenCalledWith('j1', false, 3));
  });

  it('removal does not start when the waiting backups cannot be counted', async () => {
    mocks.getBackupPlaces.mockRejectedValue('Cannot read the backup data');
    askToRemove();
    expect(await screen.findByRole('alert')).toBeInTheDocument();
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(mocks.removeJournal).not.toHaveBeenCalled();
  });

  it('renders journal list when journals are configured', () => {
    setJournals([
      {
        id: 'j1',
        name: 'My Diary',
        path: '/home/user/diary',
        auto_protected: false,
        require_all_auth: false,
        db_filename: 'diary.db',
      },
    ]);
    renderWithI18n(() => <JournalPicker />);

    expect(screen.getByText('My Diary')).toBeInTheDocument();
    expect(screen.getByText('/home/user/diary')).toBeInTheDocument();
    expect(screen.getByTestId('journal-open-button')).toBeInTheDocument();
  });

  it('calls switchJournal and refreshAuthState when Open is clicked', async () => {
    setJournals([
      {
        id: 'j1',
        name: 'Work Journal',
        path: '/home/testuser/journals/work',
        auto_protected: false,
        require_all_auth: false,
        db_filename: 'diary.db',
      },
    ]);
    renderWithI18n(() => <JournalPicker />);

    const openBtn = screen.getByTestId('journal-open-button');
    fireEvent.click(openBtn);

    await vi.waitFor(() => {
      expect(mocks.switchJournal).toHaveBeenCalledWith('j1');
      expect(mocks.refreshAuthState).toHaveBeenCalled();
    });
  });

  it('shows error when Open Existing is clicked and the selected file is not valid', async () => {
    mocks.checkJournalPath.mockResolvedValue(false);

    // Override plugin-dialog mock to return a file path
    const dialogMock = await import('@tauri-apps/plugin-dialog');
    vi.mocked(dialogMock.open).mockResolvedValueOnce('/some/folder/myjournal.db');

    renderWithI18n(() => <JournalPicker />);

    const openExistingBtn = screen.getByText(/open existing/i);
    fireEvent.click(openExistingBtn);

    await vi.waitFor(() => {
      expect(mocks.checkJournalPath).toHaveBeenCalledWith('/some/folder/myjournal.db');
    });

    // After failed check, addMode becomes 'open' with an error shown
    await vi.waitFor(() => {
      expect(screen.getByText(/not a valid diary database/i)).toBeInTheDocument();
    });
  });

  describe('Create New Journal — non-Flatpak', () => {
    it('opens a native save dialog pre-filled with the default location', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      renderWithI18n(() => <JournalPicker />);

      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => expect(dialogMock.save).toHaveBeenCalled());
      expect(mocks.getDefaultJournalDir).toHaveBeenCalled();
      expect(dialogMock.save).toHaveBeenCalledWith(
        expect.objectContaining({
          defaultPath: '/home/testuser/Documents/Mini Diarium/diary.db',
        }),
      );
    });

    it('returns to the initial screen when the save dialog is cancelled', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce(null);

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => expect(dialogMock.save).toHaveBeenCalled());
      expect(screen.getByText(/create new journal/i)).toBeInTheDocument();
      expect(screen.getByText(/open existing/i)).toBeInTheDocument();
      expect(screen.queryByPlaceholderText(/e\.g\. my journal/i)).not.toBeInTheDocument();
    });

    it('derives the name and shows a read-only path hint after confirming the save dialog', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/testuser/elsewhere/work.db');

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => {
        expect(screen.getByPlaceholderText(/e\.g\. my journal/i)).toHaveValue('work');
      });
      const hint = screen.getByText('/home/testuser/elsewhere');
      expect(hint).not.toHaveAttribute('title');

      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(mocks.checkJournalPath).toHaveBeenCalledWith('/home/testuser/elsewhere/work.db');
        expect(mocks.addJournal).toHaveBeenCalledWith(
          'work',
          '/home/testuser/elsewhere',
          'work.db',
        );
      });
    });

    it('shows a friendly error and does not create the journal when a file already exists there', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/testuser/elsewhere/work.db');
      mocks.checkJournalPath.mockResolvedValue(true);

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(dialogMock.save).toHaveBeenCalled());

      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(screen.getByRole('alert')).toHaveTextContent(/already exists/i);
      });
      expect(mocks.addJournal).not.toHaveBeenCalled();

      // Non-Flatpak has no inline field to change the filename — "Choose a different
      // location…" must re-open the save dialog rather than leaving the user stuck.
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/testuser/elsewhere/other.db');
      fireEvent.click(screen.getByText(/choose a different location/i));

      await vi.waitFor(() => {
        expect(dialogMock.save).toHaveBeenCalledTimes(2);
        expect(screen.getByPlaceholderText(/e\.g\. my journal/i)).toHaveValue('other');
      });
    });

    it('Cancel clears a pending path conflict so it does not leak into the next attempt', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/testuser/elsewhere/work.db');
      mocks.checkJournalPath.mockResolvedValue(true);

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(dialogMock.save).toHaveBeenCalled());
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));
      await vi.waitFor(() => {
        expect(screen.getByText(/choose a different location/i)).toBeInTheDocument();
      });

      fireEvent.click(screen.getByRole('button', { name: /^cancel$/i }));
      await vi.waitFor(() => {
        expect(screen.getByText(/create new journal/i)).toBeInTheDocument();
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      });

      mocks.checkJournalPath.mockResolvedValue(false);
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/testuser/elsewhere/fresh.db');
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => {
        expect(screen.getByPlaceholderText(/e\.g\. my journal/i)).toHaveValue('fresh');
      });
      expect(screen.queryByText(/choose a different location/i)).not.toBeInTheDocument();
    });

    it('shows a sanitized error when the default location cannot be resolved', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      mocks.getDefaultJournalDir.mockRejectedValue(
        new Error('Could not prepare the default journal folder: Access is denied. (os error 5)'),
      );

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => {
        expect(screen.getByRole('alert')).toBeInTheDocument();
      });
      // The raw OS detail must not reach the user.
      expect(screen.getByRole('alert')).not.toHaveTextContent(/os error/i);
      // The dialog must never open when the default location itself could not be resolved.
      expect(dialogMock.save).not.toHaveBeenCalled();
    });
  });

  describe('Create New Journal — Flatpak', () => {
    beforeEach(() => {
      setIsFlatpak(true);
      flush();
    });

    it('shows the dialog-free form with a Filename field instead of opening a dialog', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      renderWithI18n(() => <JournalPicker />);

      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => {
        expect(screen.getByText('/home/testuser/Documents/Mini Diarium')).toBeInTheDocument();
      });
      expect(mocks.getDefaultJournalDir).toHaveBeenCalled();
      expect(dialogMock.save).not.toHaveBeenCalled();
      expect(screen.getByDisplayValue('diary.db')).toBeInTheDocument();
    });

    it('lets Browse… override the pre-filled default location', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.open).mockResolvedValueOnce('/home/testuser/elsewhere');

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));

      await vi.waitFor(() => {
        expect(screen.getByText('/home/testuser/Documents/Mini Diarium')).toBeInTheDocument();
      });

      fireEvent.click(screen.getByRole('button', { name: /^browse/i }));

      await vi.waitFor(() => {
        expect(screen.getByText('/home/testuser/elsewhere')).toBeInTheDocument();
      });
      expect(screen.queryByText('/home/testuser/Documents/Mini Diarium')).not.toBeInTheDocument();
    });

    it('creates the journal with the typed name and filename', async () => {
      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(mocks.getDefaultJournalDir).toHaveBeenCalled());

      fireEvent.input(screen.getByPlaceholderText(/e\.g\. my journal/i), {
        target: { value: 'Work' },
      });
      fireEvent.input(screen.getByDisplayValue('diary.db'), {
        target: { value: 'work.db' },
      });
      flush();
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(mocks.checkJournalPath).toHaveBeenCalledWith(
          '/home/testuser/Documents/Mini Diarium/work.db',
        );
        expect(mocks.addJournal).toHaveBeenCalledWith(
          'Work',
          '/home/testuser/Documents/Mini Diarium',
          'work.db',
        );
      });
    });

    it('checks and registers the same normalized filename', async () => {
      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(mocks.getDefaultJournalDir).toHaveBeenCalled());

      fireEvent.input(screen.getByPlaceholderText(/e\.g\. my journal/i), {
        target: { value: 'Work' },
      });
      // Inner whitespace is part of the name; only the edges are free-text noise.
      fireEvent.input(screen.getByDisplayValue('diary.db'), {
        target: { value: '  work  notes.db ' },
      });
      flush();
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(mocks.addJournal).toHaveBeenCalled();
      });
      expect(mocks.checkJournalPath).toHaveBeenCalledWith(
        '/home/testuser/Documents/Mini Diarium/work  notes.db',
      );
      expect(mocks.addJournal).toHaveBeenCalledWith(
        'Work',
        '/home/testuser/Documents/Mini Diarium',
        'work  notes.db',
      );
      // The field shows the name that was registered.
      // The default matcher collapses whitespace, so read the raw value instead.
      expect(screen.getByDisplayValue(/work\s+notes\.db/)).toHaveValue('work  notes.db');
    });

    it('shows a friendly error when the backend refuses the filename', async () => {
      mocks.addJournal.mockRejectedValue(new Error('Invalid journal filename'));

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(mocks.getDefaultJournalDir).toHaveBeenCalled());

      fireEvent.input(screen.getByPlaceholderText(/e\.g\. my journal/i), {
        target: { value: 'Work' },
      });
      fireEvent.input(screen.getByDisplayValue('diary.db'), {
        target: { value: 'a/b.db' },
      });
      flush();
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(screen.getByRole('alert')).toHaveTextContent(/filename cannot be used/i);
      });
      expect(mocks.switchJournal).not.toHaveBeenCalled();
    });

    it('shows a friendly error and does not create the journal when a file already exists there', async () => {
      mocks.checkJournalPath.mockResolvedValue(true);

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => expect(mocks.getDefaultJournalDir).toHaveBeenCalled());

      fireEvent.input(screen.getByPlaceholderText(/e\.g\. my journal/i), {
        target: { value: 'Work' },
      });
      flush();
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => {
        expect(screen.getByRole('alert')).toHaveTextContent(/already exists/i);
      });
      expect(mocks.addJournal).not.toHaveBeenCalled();
    });
  });

  describe('dialog path style', () => {
    /** Picks `selected` in the Open Existing dialog and confirms with the derived name. */
    const openExisting = async (selected: string) => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.open).mockResolvedValueOnce(selected);
      mocks.checkJournalPath.mockResolvedValue(true);

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/open existing/i));
      await vi.waitFor(() => {
        expect(screen.getByRole('button', { name: /^open$/i })).toBeInTheDocument();
      });
      fireEvent.click(screen.getByRole('button', { name: /^open$/i }));
    };

    it('registers the picked Unix file when its name contains a backslash', async () => {
      await openExisting('/home/u/work\\notes.db');

      await vi.waitFor(() => expect(mocks.addJournal).toHaveBeenCalled());
      expect(mocks.checkJournalPath).toHaveBeenCalledWith('/home/u/work\\notes.db');
      // On Linux and macOS `\` is part of the name, so the same file is registered.
      expect(mocks.addJournal).toHaveBeenCalledWith('work\\notes', '/home/u', 'work\\notes.db');
    });

    it('shows the backend filename error when it refuses a backslash name', async () => {
      mocks.addJournal.mockRejectedValue(new Error('Invalid journal filename'));

      await openExisting('/home/u/work\\notes.db');

      await vi.waitFor(() => {
        expect(screen.getByRole('alert')).toHaveTextContent(/filename cannot be used/i);
      });
      expect(mocks.switchJournal).not.toHaveBeenCalled();
    });

    it('splits a Windows path on backslashes when opening a journal', async () => {
      await openExisting('C:\\Users\\u\\Journals\\work.db');

      await vi.waitFor(() => expect(mocks.addJournal).toHaveBeenCalled());
      expect(mocks.addJournal).toHaveBeenCalledWith('work', 'C:\\Users\\u\\Journals', 'work.db');
    });

    it('joins a Unix folder that contains a backslash with a forward slash', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce('/home/u/my\\dir/work.db');

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => {
        expect(screen.getByPlaceholderText(/e\.g\. my journal/i)).toHaveValue('work');
      });
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => expect(mocks.addJournal).toHaveBeenCalled());
      expect(mocks.checkJournalPath).toHaveBeenCalledWith('/home/u/my\\dir/work.db');
      expect(mocks.addJournal).toHaveBeenCalledWith('work', '/home/u/my\\dir', 'work.db');
    });

    it('joins a Windows folder with a backslash when creating a journal', async () => {
      const dialogMock = await import('@tauri-apps/plugin-dialog');
      vi.mocked(dialogMock.save).mockResolvedValueOnce('C:\\Users\\u\\Journals\\work.db');

      renderWithI18n(() => <JournalPicker />);
      fireEvent.click(screen.getByText(/create new journal/i));
      await vi.waitFor(() => {
        expect(screen.getByPlaceholderText(/e\.g\. my journal/i)).toHaveValue('work');
      });
      fireEvent.click(screen.getByRole('button', { name: /^add$/i }));

      await vi.waitFor(() => expect(mocks.addJournal).toHaveBeenCalled());
      expect(mocks.checkJournalPath).toHaveBeenCalledWith('C:\\Users\\u\\Journals\\work.db');
      expect(mocks.addJournal).toHaveBeenCalledWith('work', 'C:\\Users\\u\\Journals', 'work.db');
    });
  });

  it('shows a friendly error when the journal is already in the list', async () => {
    mocks.addJournal.mockRejectedValue(new Error('Journal is already in your list'));

    renderWithI18n(() => <JournalPicker />);
    await createJournalNamed('Work');

    await vi.waitFor(() => {
      expect(screen.getByRole('alert')).toHaveTextContent(/already in your list/i);
    });
  });

  it('applies scroll constraint to journal list when more than 5 journals exist', () => {
    const manyJournals: JournalConfig[] = Array.from({ length: 6 }, (_, i) => ({
      id: `j${i}`,
      name: `Journal ${i}`,
      path: `/home/testuser/journals/journal-${i}`,
      auto_protected: false,
      require_all_auth: false,
      db_filename: 'diary.db',
    }));
    setJournals(manyJournals);
    renderWithI18n(() => <JournalPicker />);

    const list = screen.getByRole('list');
    expect(list).toHaveClass('max-h-96');
    expect(list).toHaveClass('overflow-y-auto');
  });

  it('applies scroll constraint to journal list even with 5 or fewer journals', () => {
    const fewJournals: JournalConfig[] = Array.from({ length: 3 }, (_, i) => ({
      id: `j${i}`,
      name: `Journal ${i}`,
      path: `/home/testuser/journals/journal-${i}`,
      auto_protected: false,
      require_all_auth: false,
      db_filename: 'diary.db',
    }));
    setJournals(fewJournals);
    renderWithI18n(() => <JournalPicker />);

    const list = screen.getByRole('list');
    expect(list).toHaveClass('max-h-96');
    expect(list).toHaveClass('overflow-y-auto');
  });
});
