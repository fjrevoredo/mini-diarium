# Getting Started

> System requirements, creating your first encrypted journal, setting a password, the welcome tour, multiple journals, key file auth, and local-only mode.

Source: https://fenmark.app/docs/getting-started/

## System Requirements

| Platform | Minimum version |
| --- | --- |
| Windows | Windows 10 (1809) or later, 64-bit |
| macOS | macOS 10.15 Catalina or later (Intel and Apple Silicon) |
| Linux | Ubuntu 20.04+, Fedora 36+, Arch, or equivalent (`glibc` 2.31+, WebKitGTK 4.1) |

The macOS download is a universal binary, so one `.dmg` covers both Intel and Apple Silicon Macs.

macOS releases older than Catalina (Mojave 10.14 and earlier) are **not supported**. The app declares
a minimum system version, so macOS will refuse to launch it rather than starting and failing partway.

## First Launch

When you open Fenmark, the app starts at the **Journal Picker**. From there you can create a new journal or open an existing `diary.db` file.

**+ Create New Journal** opens a save dialog pre-filled with a default location and the filename `diary.db`. Pick where to save it — the default location works as-is — give the journal a name, and click **Add**.

The default location is a `Fenmark` folder inside your Documents folder (if a `Mini Diarium` folder from before the rename already exists there, the app keeps using it), or a folder inside the app's own data directory where Documents is not writable. On the Flathub build, where the app is sandboxed, a save dialog cannot reliably remember a folder outside the sandbox, so **+ Create New Journal** shows a form directly instead — with an editable Filename field plus **Browse…** and **Use default location** to choose where the file goes.

If you create a new journal, you will be asked to create a password. This password protects the key that encrypts your entries with AES-256-GCM.

**There is no password recovery.** If you forget your password, your entries cannot be recovered. Choose something memorable and keep it safe.

![Journal creation screen with password and confirm password fields](https://fenmark.app/assets/docs/getting-started-01-journal-creation-v2.webp "Setting a password for a new journal")

## Welcome Tour

The first time you create a journal, a **three-step overlay tour** appears to highlight key features:

1. **Enable the advanced toolbar**: turn on extra formatting controls in **Preferences → Writing**.
2. **Import your entries**: bring in content from Day One, Obsidian, or plain text files via the Import panel.
3. **Read the documentation**: links to the online guides and keyboard shortcut reference.

Each step shows a callout card with a direct action link. You can navigate with **Back** and **Next**, or click the **Minimize** (`⊟`) button in the card header to collapse the tour into a floating help icon (`?`) at the bottom-right of the window. Pressing **Escape** while the tour is open minimizes it. It does not quit the app or lock the journal, whatever the ESC key action is set to.

To resume or permanently dismiss the tour, click the `?` icon and choose **Resume Tour** or **Dismiss**. Completing all three steps also dismisses it automatically. The tour only ever appears once per app profile. It does not repeat on subsequent launches or when adding new journals.

## Locking and Unlocking

Your journal is encrypted whenever it is locked. After selecting a journal, enter your password to unlock it. The journal locks automatically when you close the app, and you can also lock it manually using the lock icon in the header at any time.

![Fenmark main window with the calendar sidebar and an unlocked journal entry open in the editor](https://fenmark.app/assets/docs/getting-started-02-main-app-v2.webp "The main window after writing your first entry")

The header also shows an **About** button (ⓘ) and a **bell icon** for the notification center. The bell displays an unread badge when a new release ships; click it to read what changed and mark notifications as read. Entries with more to say show a **Read more** button that opens the full write-up, with headings and lists, without leaving the app.

To reach the developer, choose **⋮ → Send feedback**, or click **Send feedback** on the unlock screen if you have not unlocked a journal yet. The dialog has four choices: **Report a bug** and **Suggest a feature** open a prefilled GitHub issue form in your browser, **Send anonymous feedback** opens the [feedback page](https://fenmark.app/feedback/) with a form that needs no account and no email address, and **Email the developer** opens your mail client with a new message to minidiarium@gmail.com. The email subject includes only the app version. Nothing is sent from the app itself; you review and send the message yourself.

As an alternative to your password, you can register a key file in **Preferences → Authentication Methods**. Once registered, use the "Key File" tab on the unlock screen and select your `.key` file to unlock without typing your password. Key files use an algorithm that is at risk, so we do not recommend new ones at this time. See [Are key files still safe to use?](https://fenmark.app/docs/faq/#are-key-files-still-safe-to-use)

You can also enable **idle auto-lock** in **Preferences → Security → Auto-Lock**. When enabled, Fenmark locks automatically after the configured period of inactivity.

If Fenmark cannot confirm that the journal locked, it hides the journal and offers a retry. Use the lock button again. Until locking succeeds, treat the journal as still open.

## Multiple Journals

You can maintain separate journals for different purposes: personal, work, travel, and so on. Each journal is an independent encrypted database file. Several journals can share one folder as long as they use different filenames — the save dialog (or the Filename field on Flatpak) lets you rename a new journal to avoid a clash.

**Adding a journal:** Use the Journal Picker's add actions. You can create a new journal — in the default location or a folder you choose — or add an existing `diary.db`.

**Where a journal can live:** any ordinary folder you can write to. The journal is registered under the exact filename you picked; the app never changes it. Four cases are refused, with an explanation:

- **A journal already in your list.** Two journals pointing at the exact same file — the same folder *and* the same filename — are refused with "already in your list", since unlocking the second one would really be asking for the first journal's password under a different name. Journals with different filenames can share a folder without any conflict.

- **A backup snapshot.** Files named `backup-*.db`, and anything inside a `backups` folder, cannot be opened as a journal, because opening one would write to it and destroy the restore point. To get a journal back from a snapshot, use **Recover a journal from a backup file…** in the journal list ([steps](https://fenmark.app/docs/backups/#recover-a-journal-from-a-backup-file)).
- **A temporary sandbox location (Flatpak only).** On the Flathub build, browsing to a folder outside the app's sandbox returns a temporary path under `/run/user/…/doc/` rather than the real one. It works at first and stops working later, so it is refused. Use the default location, or grant the app permanent access to the folder you want with [Flatseal](https://flathub.org/apps/com.github.tchx84.Flatseal) before selecting it.
- **A filename that cannot be used.** A filename that is empty, contains `/`, `\`, or control characters, or is longer than 200 bytes is refused. That is 200 letters of plain English text, and fewer for accented or non-Latin letters, which take 2 to 4 bytes each. The app keeps the rest of the filesystem's 255-unit limit free for the files it and SQLite create next to the journal. On Windows, names with `< > : " | ? *`, names that end with a dot or a space, and device names such as `CON` or `NUL` are refused too. Choose a different name. On Flatpak, spaces at the start and end of the Filename field are removed before the app checks the file. If you copy the app's settings to a different operating system and a saved journal filename is not valid there, the app does not open that journal automatically. It shows the journal list, and opening that journal shows the same error.

  The 200-byte limit applies when you add a journal. A journal that is already in your list can have a name of up to 233 bytes, so a journal added by an older version with a longer name still opens. If a journal shows "Invalid journal filename", do these steps: close Fenmark, give the journal's `.db` file a shorter name, open the app, add the file again with **Open existing**, and remove the old list entry. Your entries are in the file, so nothing is lost. These steps work for journals that use a password or a key file. Do not rename the file of a local-only journal: its key is saved with the old list entry, so the new entry cannot unlock it. To get help instead, email minidiarium@gmail.com or open an issue on GitHub.

**Switching journals:** You do not need to quit Fenmark to change journals. Click the lock icon in the header to lock the current journal, then click **← Back to Journals** on the unlock screen. The Journal Picker opens: choose the journal you want, and then unlock it. On a shared device, this lets each person select their own journal before any authentication prompt appears.

**If a journal does not open:** when the file is missing or its drive is not connected, Fenmark shows the path and what to do. See [Journal file not found](https://fenmark.app/docs/faq/#my-journal-file-is-not-found-or-not-reachable-what-can-i-do).

**Removing a journal:** Remove a journal entry from the Journal Picker. This only removes it from the configured list; the journal files on disk are not deleted. The entry of a [local-only journal](#local-only-journals-no-password) also holds its key, and the removal deletes that key. If you did not add a password or a key file, nothing can open the file or its backups after that. The dialog warns you, and you must select **Delete the key of this journal** before you can remove it. Removing the last configured journal is allowed and leaves the picker in an empty state.

If you only have one journal, the Journal Picker simply shows that single journal as the only choice.

## Local-Only Journals (No Password)

When creating a new journal, you can choose the **Local-only** mode. Instead of a user-chosen password, the app generates a random key at creation time and stores it in the OS-managed app data directory. The journal auto-unlocks on each open without a password prompt.

This mode still encrypts your entries with AES-256-GCM. The protection trade-off is important to understand: copying only the `diary.db` file to another machine will not be readable there, but anyone with access to your OS account can open the journal without any additional authentication. A risk acknowledgment checkbox is shown before creation to confirm you understand this.

You can upgrade a local-only journal to password protection at any time using **Preferences → Authentication Methods**.
