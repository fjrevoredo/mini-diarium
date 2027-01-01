# Preferences

> Configure Fenmark from the Preferences panel: choose a theme, set auto-lock timeout, adjust editor font and size, manage authentication methods, and more.

Source: https://fenmark.app/docs/preferences/

## Opening Preferences

Press `Ctrl+,` (or `Cmd+,` on macOS) to open the Preferences dialog, or click the **⋮** menu in the header and select Preferences.

Preferences are now **close-only**: there is no Save/Cancel footer. Reversible settings apply immediately as you change them.

## General Settings

| Setting | Description |
|---------|-------------|
| Theme | Light, dark, or follow system (auto) |
| Language | Interface language: Chinese (Simplified), English, French, German, Hindi, Italian, Japanese, Portuguese (Brazil), Russian, or Spanish |
| ESC key action | Do nothing, quit the app, or lock the journal when pressing Escape. Escape has no effect while a dialog is open |

## Writing Settings

| Setting | Description |
|---------|-------------|
| First day of week | Sunday, Monday, another weekday, or auto-detect from locale |
| Allow future entries | Write entries for dates that have not happened yet |
| Hide titles | Remove the title field for a minimal, distraction-free look |
| Show entry timestamps | Display creation and last-updated timestamps on each entry |
| Spellcheck | Toggle spellcheck in the editor. The dictionary follows your interface language. See "Spell check on Linux" below if you are on Linux |
| Toolbar items | Configure which formatting controls appear in the editor toolbar and their order. Each of the controls (Headings, Underline, Strikethrough, Text color, Highlight color, Blockquote, Inline code, Link, Bullet list, Numbered list, Horizontal rule, Insert image, Import Markdown, Insert timestamp, Daily headings, Text direction, Alignment, Font family, Font size, Insert existing image) can be enabled/disabled individually and reordered with ↑/↓ buttons. "Select all" and "Select none" toggle all controls at once. Bold and Italic are always present at the start of the toolbar and cannot be removed. Font family and Font size are disabled by default; enable them to get compact dropdown pickers directly in the toolbar. Note: when enabled, these dropdowns apply inline formatting to selected text (not changing this preference). To change the app-wide font default, use the "Editor font" setting below. |
| Daily headings | The list of headings that you can insert into an entry. Add, edit, remove, and reorder up to 20 headings. Changes are saved as soon as you leave a field. The list belongs to the open journal, not to the app. See [Daily Headings](https://fenmark.app/docs/writing-entries/#daily-headings) |
| Editor font size | Adjust the app-wide default body text size in the editor (12–24 px). When an entry has an entry-specific font default or inline font formatting applied to the selection, those take precedence over this app default. |
| Editor font | Choose an app-wide default font family for the editor body from bundled options or uploaded custom fonts. When an entry has an entry-specific font default or inline font formatting applied to the selection, those take precedence over this app default. See Writing Entries for the full three-level font system. |
| Timeline → Date format | Choose how the date is written next to each row in the Timeline view: Full ("Monday, January 15, 2024"), Long ("January 15, 2024"), Medium ("Jan 15, 2024"), Short ("1/15/24"), or ISO ("2024-01-15"). Every style except ISO follows your interface language; ISO is always `YYYY-MM-DD`, which keeps the date column a fixed width. Each option in the dropdown shows a live example using today's date. The default is Full. |
| Timeline → Show entry preview | Show or hide entry excerpts in the Timeline and below the calendar. When turned off, each row collapses to just the date and the title, which fits more entries on screen. On by default. |
| Timeline → Show tags | Show each entry's tags as chips under its row in the Timeline view. Click a chip to show only the entries that have that tag, and click it again to clear the filter. Turn the preview off and the tags on to see tags instead of the first line. Off by default. |

Timestamp format and precision are configured from the editor timestamp popup (clock button), not from Preferences.

![Writing preferences tab with First Day of Week, spellcheck, and the toolbar item customization list](https://fenmark.app/assets/docs/preferences-03-writing.webp "The Writing preferences tab")

### Spell check on Linux

Windows and macOS handle spell checking for you. On Linux, Fenmark uses spelling language packs installed on your computer. It does not download them automatically, but you only need to add a language pack once.

If Preferences shows a spell-check warning, start with your computer's **Software** app. Search for your language followed by “spell checking”, such as “Spanish spell checking”, install the suggested language support, then close and reopen Fenmark. Japanese dictionary availability varies; Fenmark does not provide a verified Japanese spell-check dictionary.

#### Example: Spanish spell checking on Ubuntu or Debian

Using a terminal is optional. If you prefer it, open **Terminal** (on Ubuntu, press `Ctrl` + `Alt` + `T`) and run:

```bash
sudo apt update
sudo apt install hunspell-es
```

Enter your computer password when asked. Nothing is shown while you type the password; that is normal. When the command finishes, close and reopen Fenmark.

#### Flatpak

Flatpak installs include dictionaries for eight of the ten interface languages (English, Spanish, German, French, Italian, Portuguese (Brazil), Hindi, and Russian). Chinese (Simplified) and Japanese have no bundled dictionaries, so Linux shows a warning when no compatible dictionary is available; the interface translations work normally. Updating or reinstalling Fenmark does not add these dictionaries. If you see a warning for another language, open your computer's Software app, update Fenmark, and restart it. If the warning remains, reinstall Fenmark.

#### Need more help?

Email [minidiarium@gmail.com](mailto:minidiarium@gmail.com) with your Linux distribution and the language selected in Fenmark, or [report the problem on GitHub](https://github.com/fjrevoredo/mini-diarium/issues).

#### Advanced: use another language

To use a language that is not bundled, place its `.aff` and `.dic` files in:

- Flatpak: `~/.var/app/io.github.fjrevoredo.mini-diarium/config/enchant/hunspell/`
- Everything else: `~/.config/enchant/hunspell/`

Name them after the locale you want checked, for example `nl_NL.aff` and `nl_NL.dic`. To add
Simplified Chinese spell checking, use `zh_CN.aff` and `zh_CN.dic`; for Japanese, use compatible `ja_JP.aff` and `ja_JP.dic` files.

## Security Settings

| Setting | Description |
|---------|-------------|
| Auto-Lock | Lock automatically after a configurable idle timeout |
| Lock when the window loses focus | Lock the journal a few seconds after the window loses focus — minimizing, switching to another app, or clicking another window — independent of the idle timeout. Off by default. A brief misclick outside the window doesn't trigger it if focus returns quickly, and opening a native file dialog from within Fenmark (export/import/key file) does not trigger this. When you open a link from a Fenmark screen, such as a notification or About, you normally get about 3 more seconds before the lock. Links in your entries do not get this extra time. |
| Change password | Set a new password. Confirm it is you with your current password, or with a registered key file if you forgot the password (see below) |
| Authentication Methods | View registered unlock methods; add a new key file or remove existing ones |
| Replace Encryption Key | Encrypt every entry again with a new random key. Your password and key files stay the same (see below) |

![Security preferences tab showing registered authentication methods and the key file registration form](https://fenmark.app/assets/docs/preferences-01-security.webp "The Security preferences tab")

When Fenmark locks after inactivity or loss of focus, it interrupts searches and waits up to one second for pending edits before requesting the lock. If the save could not be confirmed, check your latest edits after unlocking. A system lock can interrupt a save immediately.

At least one authentication method must remain registered. Removing the last one is blocked.

### Replace a forgotten password with a key file

If you forgot your password but you still have a key file that is registered with the journal, you can set a new password:

1. Unlock the journal with the key file (the **Key File** tab on the unlock screen).
2. Open **Preferences → Security → Change Password**.
3. Under **Confirm it is you with**, select **Registered key file**.
4. Click **Choose Key File** and select the same private key file (`.key` or `.txt`).
5. Type the new password twice and click **Change Password**.

Fenmark checks that the key file unlocks this journal before it changes anything. The new password replaces the old one in the same password slot. Your entries are not re-encrypted, and the key file stays registered.

The option shows only when the journal has a password and a registered key file, and **Require All Authentication Methods** is off. While that setting is on, you must know the current password to change it.

Backups taken before the change keep the credentials they were taken with: they still open with the old password, or with a key file that was registered when they were taken. Backups taken after the change use the new password. See [Backups](https://fenmark.app/docs/backups/#snapshots-are-encrypted-and-what-that-costs-you).

### Stop using a key file

Key files use X25519, an elliptic-curve algorithm. In December 2026, US agencies [asked for a fast move away](https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4687735/usg-follow-up-joint-statement-on-post-quantum-cryptography/) from a group of elliptic curves that includes X25519, because new mathematical findings put them at risk. They have not published an attack, so this is a precaution for writing that must stay private for many years. If somebody can break X25519, a copy of your journal or of a backup is enough to read it. They do not need your key file, and a strong password on the same journal does not stop them. Journals that never had a key file are not affected.

We plan a new type of key file that does not use this algorithm. Until then, you can remove the risk from your journal:

1. Make sure that the journal has a strong password. If it has only key files, add a password in **Preferences → Security**. If it has a weak password, change it.
2. Store the password in a safe place, such as a password manager. After step 4 it can be your only way to open the journal, and nobody can recover it.
3. Test the password. If **Require All Authentication Methods** is on, turn it off. Then lock the journal and unlock it with the password only.
4. Remove every key file under **Authentication Methods**.
5. [Replace the encryption key](#replace-the-encryption-key). Without this step, an older copy of the journal still holds the key that encrypts your entries.
6. Open **Preferences → Backups**, click **Back up now**, and then click **Check** on the new backup. Continue only if the check succeeds.
7. Delete every backup from before the replacement, in **Your backups** and in **Safety backups**. Also delete copies in cloud folders and on other devices. Fenmark takes a safety backup just before it removes a key file, and that backup still accepts the key file.

**If you removed a key file earlier** and did not replace the encryption key after that, do steps 5 to 7. Older copies still accept the key file, and they hold the same encryption key as your current journal.

These steps cannot protect a copy that somebody else already has.

### Replace the encryption key

Every journal has one random encryption key that encrypts all of its entries. Your password and key files only unlock that key. **Replace Encryption Key** makes a new random key, encrypts every entry, tag, image, attached file, and daily heading again with it, and updates every authentication method to unlock the new key.

Use it when an older copy of the journal file may be in the wrong hands, for example a copy on a lost laptop, an old cloud folder, or a shared drive. After the replacement, the current journal no longer uses the key that such a copy uses.

1. Open **Preferences → Security → Replace Encryption Key**.
2. Prove that it is you. If the journal has a password, type it. If the journal has only key files, choose a registered key file. A local-only journal needs nothing, because its key is on this device.
3. Click **Replace Encryption Key** and confirm.

Fenmark takes a backup first. Then it re-encrypts the journal in one step: if anything fails, or the app closes, the journal stays as it was with the old key. The journal stays unlocked when it is done. A large journal can take some time; do not close the app until the result shows.

Your password and key files do not change. Backups and copies taken **before** the replacement still use the old key, and the current journal cannot restore them as a whole (see [Backups](https://fenmark.app/docs/backups/#snapshots-are-encrypted-and-what-that-costs-you)). Delete the ones you do not need, including old copies in cloud folders and on other devices.

Fenmark also locks the journal by itself if an internal task fails unexpectedly, whatever these settings are. The unlock screen then says so. Unlock the journal to continue. Entries that were already saved are not affected.

## Data Settings

You can change your journal's storage location from Preferences. The `diary.db` file is moved to the new location, and future user backups go into `{new location}/backups/`. If you [chose a backup folder](https://fenmark.app/docs/backups/#choose-a-backup-folder) in **Preferences → Backups**, the backups stay in that folder.

## Plugins

The Plugins tab installs, removes and reloads import and export plugins. While the journal is locked, use **Plugins** on the unlock screen. See [Plugins](https://fenmark.app/docs/plugins/#install-and-manage-plugins).

## Advanced Settings

| Setting | Description |
|---------|-------------|
| Theme Overrides | Advanced JSON-based CSS token overrides (see below) |
| Custom fonts | Upload/remove custom `.ttf`, `.otf`, `.woff`, or `.woff2` font families used by the editor |
| Generate Debug Dump | Export a privacy-safe diagnostic JSON file (see below) |
| Recalculate Word Counts | Rescan every entry and fix any stale word count (see below) |

Custom font upload and delete stay explicit button-driven actions. If you delete the currently selected custom font, the editor font falls back to System Default immediately.

## Debug dump

**Preferences → Advanced → Diagnostics → Generate Debug Dump** writes a single JSON file you can attach to a bug report. Your journal must be unlocked, because most of what the file describes is read from the open database.

What it contains:

| Group | Fields |
|---------|-------------|
| App and platform | App version, Tauri version, debug/release build, OS, OS version, CPU architecture, WebView version |
| Database | Stored schema version, the schema version this build expects, SQLite version, database file size |
| Journals | How many journals are configured, an 8-character prefix of the active journal's id, and per journal: whether it is passwordless and whether it uses the default `diary.db` filename |
| Security settings | Whether the active journal requires all unlock methods, and whether a deprecated copy of that flag is still in `config.json` |
| Storage location | Whether the journal appears to sit inside a cloud-sync folder, and which tool it looks like (a name only, never the folder) |
| Entry statistics | Entry count, distinct days written, total words, first and last entry dates |
| Feature counts | Number of tags, tag links, images, image links, images without a thumbnail, custom font families and files, locked entries, entries with metadata, entries without a stored preview |
| Unlock methods | For each: its type (password or key file), when it was created, when it was last used |
| Backups | How many backups exist, the retention limit, the oldest and newest backup filenames, total size on disk |
| Plugins | Number of `.rhai` script files, and each registered plugin's id, whether it imports or exports, and whether it is built in. For a script that did not load: its id and a code for the reason |
| Spell checking | On Linux only: the resolved dictionary language and whether it is installed |
| Your settings | Your preferences, theme choice, theme overrides, and experimental flags |
| Recent activity | The last 200 app log records and the last 200 in-app log records |

What it never contains: your password, any encryption key, the device key for a passwordless journal, diary entry content, entry titles, tag names, unlock-method labels, journal names, or any file or folder path. Paths are stripped from log records before they are written, and the app deliberately does not record entry-level detail at the log levels that end up in the file.

The file is plain, readable JSON. Open it in any text editor before sending it if you want to check it yourself.

## Recalculate Word Counts

Word counts only update automatically when you open and save an individual entry. If you imported entries from another app, or wrote entries before a word-counting fix, their stored word count can go stale until you open each one by hand.

**Preferences → Advanced → Recalculate Word Counts** rescans every entry in the current journal and fixes any word count that no longer matches its text. Two things it deliberately does not do:

- **Locked entries are skipped.** A locked entry's word count is left exactly as it is.
- **Last-modified dates are untouched.** Fixing a stale count is not treated as editing the entry.

This is a manual, on-demand action only — there is no automatic or background recalculation.

## Theme Overrides (Advanced)

Advanced users can customize the app's color palette by overriding individual CSS theme tokens.

Open **Preferences → Advanced**, then enter a JSON object with `light` and/or `dark` keys, each mapping CSS variable names to color values:

```json
{
  "light": {
    "--bg-primary": "#fffde0",
    "--text-primary": "#1a1a1a"
  },
  "dark": {
    "--bg-primary": "#0d1117",
    "--text-primary": "#c9d1d9"
  }
}
```

Valid JSON applies immediately and is saved automatically. If JSON is invalid, an inline error is shown and the last valid saved overrides remain active. **Reset to Default** clears overrides immediately.

Overrides are re-applied automatically every time you open the app. They layer on top of the selected built-in theme.

### Supported Token Families

| Family | Example tokens |
|--------|---------------|
| Background | `--bg-primary`, `--bg-secondary`, `--bg-tertiary`, `--bg-hover`, `--bg-active` |
| Text | `--text-primary`, `--text-secondary`, `--text-tertiary`, `--text-muted`, `--text-inverse` |
| Border | `--border-primary`, `--border-secondary`, `--border-focus` |
| Interactive | `--interactive-primary`, `--interactive-primary-hover`, `--interactive-secondary`, `--interactive-secondary-hover` |
| Buttons | `--btn-primary-bg`, `--btn-primary-text`, `--btn-destructive-bg`, `--btn-destructive-text` |
| Editor | `--editor-body-text`, `--editor-heading-text`, `--editor-placeholder-text`, `--editor-blockquote-border`, `--editor-link-color` |
| Status | `--status-success-bg`, `--status-error-bg`, `--status-warning-bg`, `--status-info-bg` |

Only documented token names are accepted; unrecognized names are silently ignored. Auth and pre-unlock screens are not affected by theme overrides.

## Reset Journal

**Preferences → Data → Reset Journal** takes a best-effort safety snapshot (when possible), locks the journal, permanently deletes its database file, and reloads the app to the missing-journal screen. It does **not** recreate the database automatically.

- **Password or key-file journals:** the missing-journal screen lets you recover from backups or create a new journal at that path.
- **Local-only journals:** Fenmark keeps the device-bound key in `config.json` so existing backups remain decryptable, and refuses naive recreation over that registration. To recover, restore from a backup; to start fresh, remove the old journal registration from the journal picker and add a new journal.

Export your entries or verify your backups before resetting.
