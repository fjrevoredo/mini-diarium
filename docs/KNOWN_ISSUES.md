# Known Issues & Architectural Tradeoffs

This document is the canonical reference for the known limitations, deliberate tradeoffs and technical debt of Fenmark (formerly Mini Diarium). It has two audiences:

- **[For Users](#for-users)**: things that affect day-to-day use
- **[For Developers](#for-developers)**: architectural decisions, implementation constraints and technical debt

**By design** marks an intentional decision. **Open** marks a known gap that a later release may close. **Mitigated** marks a problem that current versions prevent or reduce.

Entries are removed when the problem is gone, and their IDs are not used again. The [changelog](../CHANGELOG.md) records the fixes. Work on open entries is tracked in [TODO.md](todo/TODO.md).

---

## For Users

### Journals and access

#### KI-1: No concurrent access
**Status:** By design

Open a journal in only one place at a time. Fenmark does not coordinate two app windows or two computers that use the same file. If a sync tool copies the file while two computers change it, one set of changes can be lost, or the file can be damaged.

**Workaround:** Close or lock the journal on one computer, and wait for the sync to finish, before you open it on another. To sync only backups, [select a backup folder](../website/docs-src/09-backups.md#choose-a-backup-folder) in the synced folder. Better support for sync tools is tracked as TODO-0018.

#### KI-2: No password recovery
**Status:** By design

If you lose every registered credential, nobody can open the journal. A recovery service would need a copy of your credentials, which would defeat the encryption.

**Mitigation:** Keep a copy of the password in a safe place, such as a password manager. A registered key file can also unlock the journal and set a new password, unless **Require All Authentication Methods** is on, but read KI-29 first.

#### KI-29: Key files use an algorithm that is at risk
**Status:** Open (TODO-0221)

Key files use the elliptic curve X25519. In December 2026, US agencies [asked for a fast move](<https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4687735/usg-follow-up-joint-statement-on-post-quantum-cryptography/>) away from this group of algorithms. If somebody can break X25519, a copy of a journal or backup with a registered key file is enough to read it, even if the journal also has a strong password. No attack is published. Journals that never had a key file are not affected. If you removed a key file earlier, older copies still hold its slot and the same encryption key, so the workaround applies to you too.

**Workaround:** [Stop using a key file](../website/docs-src/07-preferences.md#stop-using-a-key-file). The steps do not protect copies that somebody already has.

#### KI-8: No minimum password length
**Status:** By design

Fenmark accepts any password that is not empty. The strength indicator guides you, but it does not refuse a weak password. Argon2id (64 MB of memory, 3 iterations) makes each guess slow. It cannot protect a password that is short or easy to guess if someone has a copy of the file.

#### KI-20: A local-only journal depends on one installation
**Status:** By design

A journal without a password has its key only in the settings of the Fenmark installation that made it, and only while the journal is in the journal list. After you remove the list entry or lose the app data, nothing can open the journal or its backups. Since 0.11.0, the Remove dialog warns about this.

**Workaround:** Add a password if you want to move the journal or keep its backups on another device. A key file works too, but read KI-29 first.

#### KI-13: Journals that share a folder show each other's filenames
**Status:** By design

Anyone who can browse a folder sees the database filename and the `backups/{name}` folder of every journal in it. The content stays encrypted.

**Workaround:** Give a journal its own folder if its filename is sensitive.

#### KI-12: Versions before 0.7.4 cannot detect a newer journal
**Status:** Mitigated in v0.7.4

Versions before 0.7.4 have no check for a journal from a newer version, and they do not know attachments. In a journal with attachments from 0.7.4 to 0.8.1, such a version cannot delete an entry that has files. If it saves that entry, it removes the inline 📎 references. The files stay.

**Workaround:** Update Fenmark on every computer that shares the journal. Version 0.7.4 and later refuse a journal that is too new.

### Backups

#### KI-11: A backup file cannot be opened as a journal
**Status:** By design

To open a snapshot as a journal would write to it and destroy the restore point. Fenmark therefore refuses a `backup-*.db` file and any file inside a `backups/` folder in **+ Open Existing**.

**Workaround:** In the journal list, use **Recover a journal from a backup file…**. It makes a new journal from a copy.

#### KI-21: Old credentials still open old backups
**Status:** By design

A backup keeps the credentials from the time when it was made. After you change a password or remove a key file, the old password or key file still opens the older backups.

**Workaround:** If a credential is no longer safe, delete the backups from before the change, including copies on other devices.

### Entries, images and attachments

#### KI-6: Images and attachments make the journal and its backups larger
**Status:** By design

Images and attachments are encrypted inside the journal file, so the journal stays one file. Each unique image or file is stored once. Images that you add in the editor are reduced to at most 1200×1200 px. Imported images keep their size, up to 20 MB each. An entry with many large images opens and saves more slowly, because the editor needs all of them.

#### KI-19: Attachments have a 20 MB limit and no preview
**Status:** Open (TODO-0118, TODO-0119)

Each attached file can have up to 20 MB, because Fenmark encrypts it as one block in memory. Fenmark cannot show an attachment. Save a copy and open it in another app.

#### KI-23: The cursor can be too tall on macOS and Linux
**Status:** Fixed for normal text (TODO-0008, [#118](https://github.com/fjrevoredo/mini-diarium/issues/118)). The rest waits for [WebKit bug 249621](https://bugs.webkit.org/show_bug.cgi?id=249621)

The web engine of macOS and Linux draws the text cursor too tall from the second line of a paragraph on. Fenmark hides the extra part. The cursor can still be too tall next to larger text, at some line wraps, while you use an input method (IME), and for a moment after two or more Shift+Enter in a row. The text is not affected.

### Search, import and export

#### KI-3: Search reads all entries for each query
**Status:** By design (security tradeoff)

Fenmark keeps no search index, because a plaintext index would put your writing on the disk without encryption. Each search decrypts the entries in memory instead. The time grows with the size of the journal, and a search shows at most 200 results.

#### KI-4: Import does not detect duplicates
**Status:** By design

An import always creates new entries, so a second import of the same file creates every entry again. An earlier version merged entries, but its rules were not reliable and could lose text. An import that fails or is cancelled changes nothing, so you can safely start it again.

#### KI-7: Exported files are not encrypted
**Status:** By design

JSON, Markdown, PDF and plugin exports contain readable text, so that other tools can use them. A Markdown export can also write your attachments to an `assets/` folder without encryption. Protect these files yourself.

#### KI-16: Only the Markdown export with an `assets/` folder contains attached files
**Status:** Open (TODO-0135)

JSON exports and export plugins get only the name, type and size of an attachment. PDF and **Markdown (inline images)** show only its name. The export dialog does not warn about this. Do not use a JSON export as the only copy of a journal with attachments. Use a [backup](../website/docs-src/09-backups.md), which contains everything.

#### KI-18: PDF export of a large journal is slow
**Status:** Open (TODO-0195)

Fenmark prepares the complete document again for each page, so the time grows with the square of the journal size. The window can stop responding during the last steps.

**Workaround:** Export one month or a shorter date range at a time.

### Installation and platforms

#### KI-14: The Windows and macOS downloads have no trusted signature
**Status:** Open on Windows (TODO-0109)

Windows SmartScreen can show a warning for the `.exe` and `.msi` installers, also through WinGet. They carry a test certificate until SignPath issues the production certificate. macOS Gatekeeper can say that the app is damaged, because the app has no Apple Developer signature. The Microsoft Store version is signed and shows no warning.

**Workaround:** See [Installation](INSTALLATION.md).

#### KI-15: The Microsoft Store version has separate app data
**Status:** By design (Windows packaging)

Windows gives the Store version its own data folder. Journals and settings from the GitHub or WinGet version do not appear in it, and the reverse is also true. [Installation](INSTALLATION.md#microsoft-store-windows) has the details.

#### KI-10: On Flatpak, journals outside the sandbox do not open reliably
**Status:** Open (TODO-0198, [#370](https://github.com/fjrevoredo/mini-diarium/issues/370))

The Flathub version has direct access only to its own data folder. For any other folder, the desktop gives Fenmark a temporary path under `/run/user/<uid>/doc/`, which can stop working later. Fenmark refuses such a path for a new journal, for a journal move and for a backup folder. A journal that an older version saved with such a path can become unreachable.

**Workaround:** Use the default location. For another folder, give permanent access with Flatseal or with `flatpak override --user --filesystem=/path/to/folder io.github.fjrevoredo.mini-diarium`, and then select the folder. If a saved journal no longer opens, add it again from its real folder.

#### KI-17: Markdown export with pictures or attachments fails on Flatpak
**Status:** Open (TODO-0206)

With default permissions, Flatpak lets Fenmark write the selected file but not a new `assets/` folder next to it. The export fails and saves no file.

**Workaround:** Use **Markdown (inline images)**, or give Fenmark permanent access to the folder.

#### KI-24: On Linux, a scrollbar can cover the edge of a control
**Status:** Open (TODO-0213)

In areas that scroll, the scrollbar lies over the content and takes the clicks at the right edge. This can affect rows in the sidebar, tag menu, search results and image picker, and the chips below an entry. The affected areas were found in the code and are not all tested.

**Workaround:** Click further to the left, or use the keyboard.

#### KI-25: Spell check on Linux needs a dictionary
**Status:** By design

Linux packages use the dictionaries of the system. The Flatpak includes dictionaries for all interface languages except Chinese and Japanese. See [Preferences](../website/docs-src/07-preferences.md#spell-check-on-linux).

### Interface and support

#### KI-26: Some messages are not translated correctly
**Status:** Open (TODO-0145, TODO-0153)

Some error messages, mostly about attachments, appear in English in every language. Russian counts such as 2 to 4 use the wrong plural form.

#### KI-27: No debug dump for a locked journal
**Status:** Open (TODO-0094)

You must unlock a journal before you can create a debug dump. If you cannot unlock it, describe the problem and the message on the screen in your report.

#### KI-28: The minimized tour button covers the word count
**Status:** Open (TODO-0204)

After you minimize the first-run tour, its Help button covers the end of the word count.

**Workaround:** Click the button and select **Dismiss**, or complete the tour.

### Security limits

[SECURITY.md](../SECURITY.md#known-security-limitations) is the authority for security limits. It covers the details of a journal file that are not encrypted, keys in memory, swap and hibernation files, and the platforms where the operating system does not block network access for the app process.

---

## For Developers

### AT-1: One database connection behind one mutex
**Status:** By design

`DiaryState` holds a `Mutex<Option<DatabaseConnection>>`, and commands on the open journal take turns. There are no concurrent reads. An `RwLock` would not help, because a `rusqlite` connection cannot be shared between threads. Slow work such as file reads and formatting must run outside the mutex and check the session again afterwards (`with_same_session` in `commands/auth/mod.rs`).

### AT-2: The editor stores HTML, not Markdown
**Status:** By design

The `text` field of an entry is HTML from TipTap. This has three consequences:

- Markdown export converts HTML and loses some detail for complex nodes.
- Imported HTML and pasted Markdown pass an allowlist. The normal save path does not sanitize the HTML again.
- A change to the editor schema can make old entries load differently, because ProseMirror drops markup that it does not know.

### AT-3: The editor holds images as base64
**Status:** By design

Since schema v10, images are in the encrypted `images` table, and the saved HTML holds `image-id://<id>` references. The editor still works with `data:` URLs. Opening an entry loads all of its full-size images, and a save sends them back to the backend, which removes duplicates by fingerprint. The cost grows with the total image size of the entry (see KI-6).

### AT-4: No persistent search index
**Status:** By design (security tradeoff)

Search is a scan in `crates/mini-diarium-core/src/search/`. `// Search index hook:` comments in `db/queries/entries/{insert,update,delete}.rs` (core) and `src-tauri/src/commands/plugin.rs` mark where an encrypted index could attach. An index must not write plaintext to the disk. The constraints are in [src-tauri/AGENTS.md](../src-tauri/AGENTS.md).

### AT-6: Rhai export scripts use `fn format_entries`, not `fn export`
**Status:** By design (language constraint)

`export` is a reserved keyword in Rhai.

### AT-8: `rand_core` stays on 0.6
**Status:** Open (source migration needed)

`rand_core` 0.10 removed `OsRng` and renamed `RngCore`. Before the version bump in the three app manifests, move the call sites to the `rand` 0.10 API. In production code these are `crypto/cipher.rs` (crypto crate) and `db/schema/master_key.rs` (core). The others are in tests. `crypto/password.rs` uses the `OsRng` that `argon2` re-exports, so it follows the `argon2` version instead.

### AT-11: The last auth slot cannot be removed
**Status:** By design

`remove_auth_method` in `commands/auth/auth_slots.rs` refuses to delete the last slot, so that a user cannot lock themselves out.

### AT-12: Settings are in several `localStorage` keys
**Status:** Known complexity

User settings are in `preferences`, `theme-preference` and `theme-overrides`. Code that resets, exports or migrates settings must handle all three. Other keys hold app state: `feature-flags`, `notifications-read`, `project-support-checklist`, and the onboarding and support-milestone keys. The rules for new settings are in the [settings storage decision](decisions/2026-05-settings-storage-taxonomy.md).

---

## Technical Debt

### TD-1: Frontend test coverage has gaps
**Status:** Open

`Sidebar.tsx` has no direct tests. `OnboardingOverlay.tsx`, `DiaryEditor.tsx` and `src/lib/pdf.ts` have tests, but most of their code is not covered. Run `bun run coverage:check` for current numbers.

### TD-2: No tests through the Tauri command layer
**Status:** Open

Backend tests call the core crate and the inner functions of the commands. They do not go through Tauri's `invoke` and `State` injection. Only the E2E suite covers that path.

### TD-3: No error boundaries
**Status:** Open

No component uses the error boundary of Solid 2 (`Errored`), and there is no global error handler. An uncaught error in a component can leave a part of the window, or all of it, blank without a message.

### TD-4: `menu.rs`, `screen_lock.rs` and `window_focus.rs` have no unit tests
**Status:** Open

They need live operating system handles. No E2E spec covers the native menu, the OS session lock or the native focus events either. Check changes by hand on each platform.

### TD-5: The app data directory resolution has no unit tests
**Status:** Open

`resolve_app_data_dir` and `has_legacy_app_state` in `src-tauri/src/lib.rs` depend only on paths and files, so a test with a temporary folder can cover them.

### TD-6: CI runs the E2E suite only on Linux
**Status:** Open

WebView2 (Windows) is covered only by local runs, and WKWebView (macOS) only by hand. Green CI does not prove that platform-specific code works. See [e2e/AGENTS.md](../e2e/AGENTS.md).

### TD-7: Open robustness gaps in the backend
**Status:** Open

| Gap | Tracked as |
|-----|------------|
| `recalculate_all_word_counts` reads the entries before its write transaction, so another connection can change an entry in between | TODO-0141 |
| A snapshot gets its final name before it is verified, so a crash between the two steps can leave an unchecked file | TODO-0178 |
| After a failed journal move, the app can look for the backups in the wrong folder; a disconnected `backups` link is not reported | TODO-0176 |
| The debug dump and key file writers do not refuse `config.json` or a journal file as the destination | TODO-0214 |
| `journal_file_state_inner` logs errors from the recovery of a journal move or creation, and continues | TODO-0209 |
| On Linux, an empty mount point can look like a missing journal during the recovery of a move | TODO-0210 |
| Config reload failures and the Unix paths of the move recovery need direct tests | TODO-0211 |

---

*Last reviewed: 2026-12-28. For the security threat model, see [SECURITY.md](../SECURITY.md). For all open work, see [TODO.md](todo/TODO.md).*
