## What's Changed

Fenmark 0.10.0 adds daily headings: save the topics you write about every day, then insert them from the toolbar or with a keyboard shortcut. It also protects unsaved text better when you close the app, switch entries, or lock the journal, and it updates your journal to a format that older versions cannot open.

### Added

- **Local development**: Added a read-only environment check, isolated Windows desktop sessions with automatic port selection, synthetic journal fixtures, controlled IPC timing, and a dry-run retention report. See the [developer guide](docs/agent-development.md).
- **Daily headings**: Save the topics that you write about every day in Preferences → Writing, and insert them into an entry from the new toolbar menu or with `Ctrl+1` to `Ctrl+9` (`Cmd` on macOS). Each journal has its own list of up to 20 headings, encrypted in the journal file. Nothing is inserted automatically.

### Changed

- **Journal schema v16**: Fenmark updates your journal when you first open it and takes a backup before that. Older versions then refuse to open the journal, so update Fenmark on every computer that shares it.
- **The old website address forwards to fenmark.app**: The `mini-diarium.com` homepage now forwards directly to [fenmark.app](https://fenmark.app/), like all its other pages. The website footer keeps a "formerly Mini Diarium" note, and links in the app's notifications point to fenmark.app.

### Fixed

- **Import Markdown**: Importing a Markdown file into an entry that already has text no longer adds a horizontal rule, and the imported text always starts in a new paragraph.
- **Backup documentation**: The docs now say which backups stop their action when they fail: schema migration, encryption-key replacement, and whole-journal restore.
- **Keyboard focus**: Selecting a More menu item quickly no longer pulls focus away from a field you have started using.
- **Image storage**: Saving text no longer scans every image in the journal. Removing the last reference to an image still deletes its stored copy.
- **Search**: Large searches now retain only the first 200 results while counting every match. Replacing or closing a search cancels the previous scan.
- **Calendar and Timeline**: Editing an entry refreshes its preview without rereading every journal date. Imports and deletions now refresh calendar markers, including the active tag filter.
- **Closing Fenmark**: Window close and Quit now wait for pending edits. A failed or timed-out save keeps the window open, and repeated close requests cannot skip the save.
- **Editor navigation**: Changing days, switching entries, opening Timeline, and restoring entries to the open day now wait for pending edits. A failed save keeps the draft available for retry. Pausing after clearing a draft keeps it editable, and browsing title-only entries leaves them unchanged. New edits survive a close timeout while an entry is being created.
- **Automatic locking**: Idle and focus-loss locks interrupt searches and limit the wait for pending edits, even during a manual lock. A warning on unlock tells you when the last save could not be confirmed. If locking fails during recovery, retrying keeps the journal hidden.
- **Auto-save**: Writes run in order, unchanged entries keep their timestamps, and a failed save offers a retry. Blank saves cannot silently overwrite stored text in entries without attachments. Clearing a failed new draft lets you leave without saving a blank entry.
- **Journal isolation**: A failed editor startup now locks the journal again. A delayed editor operation can no longer read or change an entry with the same ID in a switched, reopened, or restored journal.
- **Search while typing**: Changing the query immediately removes old results. A delayed reply can no longer make an entry from the previous search selectable.
- **Search results after a lock**: A search that was still running when the journal locked, or when you cleared the search box, can no longer put its results back.
- **Typing in the title directly after unlock**: On a slow or busy computer, the cursor could jump from the title to the entry body while you typed, so the rest of the title went into the body. The app now leaves the cursor where it is when you press a key or click first.
- **Local development**: The Windows agent launcher now keeps Tauri and its child tools in a dedicated hidden console to prevent intermittent startup interruptions.
- **Website links and missing pages**: Links between sections on the website's Navigating docs page open the correct page again. An address that does not exist now shows a "Page not found" page instead of the homepage. The FAQ link to the privacy policy works again, and an address without its final slash no longer passes through an unencrypted `http://` address.
