# TODO Extra Detail

Implementation detail and structured notes for specific TODO items in [`TODO.md`](TODO.md). Each section uses a `TODO-XXXX-YY` ID linking back to its parent TODO entry (e.g. `TODO-0038-01` belongs to `TODO-0038`). The order is the order of `TODO.md`. Sections of closed items are in [`TODO_EXTRA_ARCHIVE.md`](TODO_EXTRA_ARCHIVE.md).

---

## TODO-0221-01: Replace X25519 key files with symmetric key files

Parent: [`TODO-0221: Replace X25519 key files with symmetric key files`](TODO.md)

**Decision (2027-01-01, maintainer)**: symmetric design.

**Why**

- The [joint statement of 2026-12-30](https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4687735/usg-follow-up-joint-statement-on-post-quantum-cryptography/) asks for an accelerated move away from "Prime Field Elliptic Curves other than P-384 or P-521 (such as EC DH P-256, EC DSA P-256, or Ed25519)". It does not name X25519, but X25519 is in the group and uses the same underlying curve as Ed25519.
- [NIST](<https://csrc.nist.gov/projects/crypto-transitions>) deprecates elliptic curves smaller than 384 bits now and disallows them for new protection after 2027-12-31. Its tables do not name X25519. Recomputing keys for data that is already protected stays allowed, which fits the plan to keep old slots readable. These rules do not bind this project.
- No attack is published. The [statement of 2026-12-02](<https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/article/4662453/joint-statement-from-oncd-nsa-and-cisa-on-recent-advances-in-cryptographic-and/>) says that the advances "do not present an immediate and widespread threat".
- `auth_slots` stores the recipient public key in `public_key` and the ephemeral public key in the first 32 bytes of `wrapped_key`. A copy of the journal is therefore enough for the attack, and the weakest slot decides.

**Rejected alternative**: hybrid X25519 + ML-KEM-768. It keeps rotation as it is, but the `ml-kem` 0.3.8 and `x-wing` 0.1.1 crates state that they were never independently audited, X-Wing is still an Internet-Draft, and the crate implements an older draft.

**Design constraints**

- The key file holds 32 random bytes from the OS random source, in a format that the app can tell apart from the old hex file. Derive the wrapping key with HKDF-SHA256 and a new info string, and wrap with AES-256-GCM. Bind a versioned header as associated data, as the password slot v2 does.
- Never reuse the private key of an X25519 key file as the symmetric key. An attacker who breaks X25519 can calculate it from the public key in an old copy. Each user needs a new key file.
- The slot needs an identifier to find it for a key file, because there is no public key. The identifier must not reveal the key.
- Old `keypair` slots stay readable, so that old journals and backups still open. The app must not create new ones.

**Cost: rotation needs every key file.** `rewrap_slots` (`crates/mini-diarium-core/src/auth/rotate.rs`) re-wraps a `keypair` slot with the stored public key only. A symmetric slot needs its key file. The user must supply each registered key file, or remove its slot first. Do not store the wrapping key under the master key to avoid this: a person with the old master key could then open the new slot.

**Step that can ship first**: the app still offers new X25519 key files without a warning, while the documentation advises against them. Add a warning to `AddKeypairForm.tsx`. Also correct `requireAllAuthHint`: it compares the setting to the combined-key mode of VeraCrypt, but the app enforces it and the encryption does not. Both need all locales.

**Work**

1. ADR in `docs/decisions/`. Decide the slot type name, the file format, the identifier, `SCHEMA_VERSION` and `min_reader_version` (older versions refuse an unknown slot type in rotation). Also decide two cases for old `keypair` slots: rotation (today `rewrap_slots` makes a new X25519 wrap, so refuse it or require the removal of the slot first), and a whole-journal restore that brings an old slot back.
2. Crypto crate: the new method with round-trip, tamper and wrong-key tests.
3. Core and app: every place that handles `keypair` slots, such as registration, unlock, combined unlock, rotation, `replace_password.rs`, backup inspection and journal recovery. Registration now needs the secret key, so generate and write the file in the backend if possible. That also removes the exposure in TODO-0017.
4. Migration in the app for a journal with an old key file: register a new one, remove the old one, replace the encryption key, and warn about old backups.
5. Coordinate with TODO-0166, which changes the authorization of the same commands.
6. Documentation: `SECURITY.md`, KI-29, `KEY_FILE_AUTHENTICATION.md`, `PRIVACY.md`, the README, `USER_GUIDE.md`, `ARCHITECTURE.md`, the unlock diagrams, `src-tauri/AGENTS.md`, `API.md` of the crypto crate, the website docs, the homepage (`website/index.html`, which no longer promotes key files) and the `security-stance` skill. `PHILOSOPHY.md` names X25519 in two places. Propose the new text to the maintainer and wait.

---

## TODO-0109-01: Sign the Windows installers with the production certificate

Parent: [`TODO-0109: Sign the Windows installers with the production certificate`](TODO.md)

**Status (2026-12-24)**: On 2026-12-24 the v0.10.1 `.exe` still had the signer `Test certificate for 'Mini Diarium [OSS]'`, and `RELEASING.md` still showed `CSR PENDING`. The maintainer did the "Next step" below: after months of silence, SignPath answered (about November 2026 or earlier) that they were checking the production approval. No answer came after that.

TODO-0091 wired SignPath's GitHub Actions trusted-build-system integration into `.github/workflows/release.yml` using SignPath's **test** certificate; production signing was explicitly deferred until SignPath reviews the setup and imports the real cert into the organization. **Verified working end-to-end with the test certificate on 2026-08-28** via manual `workflow_dispatch` run [33190184892](https://github.com/fjrevoredo/mini-diarium/actions/runs/33190184892): the Windows leg's "Submit MSI/EXE signing request (SignPath)" steps succeeded, and `Get-AuthenticodeSignature` on the downloaded `.msi`/`.exe` confirmed a valid Authenticode chain signed by `Test certificate for 'Mini Diarium [OSS]'` (chain terminates in an untrusted root, as expected for a test cert). In the SignPath dashboard, the `release-signing` policy (paired with the production certificate) currently shows **CSR PENDING** — per SignPath's process this needs SignPath to review and import the certificate on their side; it is not something triggerable from this repo or the dashboard by the project owner. **Next step:** reply to the SignPath Foundation acceptance thread (Phillip Deng) confirming the pipeline is verified working with the test certificate and asking them to proceed on the `release-signing` CSR. Once SignPath confirms the production certificate is issued: update the signing policy (`SIGNPATH_SIGNING_POLICY_SLUG` secret) from `test-signing` to `release-signing`, verify a real build's `.msi`/`.exe` carry a trusted (non-test) Authenticode signature, and update `docs/releasing/RELEASING.md` "Windows Code Signing (SignPath)" (both the "Current configuration" table and the "test certificate, not release-ready" caveat) to record the cutover date.

---

## TODO-0198-01: Make journals outside the Flatpak sandbox open reliably (#370)

Parent: [`TODO-0198: Make journals outside the Flatpak sandbox open reliably (#370)`](TODO.md)

**Source**: [issue #370](https://github.com/fjrevoredo/mini-diarium/issues/370) and the [plan](../plans/2026-11-03-flatpak-home-permission-plan.md) (status: ready for approval).

- **On hold** (maintainer, 2026-12-24): the branch is not merged until there is clear guidance on the approval from Flathub.
- **IDs**: the branch calls this work TODO-0163 and TODO-0164. On `master` those IDs belong to other work. This item replaces them for the Flatpak work.
- **Branch**: `handover/issue-370-flatpak-repro` has 17 commits that are not on `master`, the last one from 2026-11-04. They include an ADR for the permission, the corrected refusal text and the documentation. Compare them with the current `master` before a merge: `master` got its own portal and plugin sandbox changes later (TODO-0177, TODO-0184).
- **Permission**: `--filesystem=home`, `/run/media`, `/media` and `/mnt` in the manifest. Neither our manifest nor the Flathub manifest has them.
- **Unreachable journal**: this part does not depend on Flathub and is done (TODO-0202, released in 0.11.0).

**Status (2026-12-31)**:

- No permission request was found at Flathub. The pull requests of the app there are version updates.
- An existing app needs a manifest pull request and a permission review, not a new submission.
- The first submission ([flathub#8283](https://github.com/flathub/flathub/pull/8283)) asked for `--filesystem=home`. Reviewers objected and pointed to the document portal and the FileChooser portal, and the line was removed. A new request must explain why the portal is not sufficient.
- The Flathub linter removed a group of permission checks on 2026-10-23 (`1d036a85`). Run the current linter on the planned lines before a request.
- Flathub does not accept AI-written manifest changes or pull request text. The maintainer writes both.
- The reporter was last told on 2026-11-10 that a fix is prepared. They do not know that it is on hold.

**Next steps**:

- [ ] Test `flatpak override --user --filesystem=/run/media io.github.fjrevoredo.mini-diarium` on the current Flathub build, with only one branch of the app installed and a test journal on a vfat USB drive:
  - [ ] **+ Open Existing** accepts the journal on the drive, and the saved path starts with `/run/media`, not `/run/user`.
  - [ ] A new entry is saved and is there after the app restarts. The app can create its `backups/` folder on the drive.
  - [ ] With the drive removed, the app shows that the journal is not available. It does not offer to create a new journal in its place.
  - [ ] The journal opens again after the drive is connected again, and after a restart of the computer, without a new file selection.
- [ ] Decide on the request to Flathub after the test. **Expected decision (2027-01-02, not final): removable drives only** (`/run/media`, `/media` and `/mnt`), because it is a smaller request than the home folder, which reviewers refused before. Journals in the home folder keep the problem and the KI-10 workaround. If the test fails, this permission alone is not the solution: keep the hold and examine the cause.
- [ ] Update the reporter on #370, but only after the decision.
- [ ] After a decision to continue: port the branch to the current `master`, and open the manifest pull request.
- [ ] Record each Flathub answer here, with the date and the link.

---

## TODO-0176-01: Keep backups and configuration consistent when a journal move fails

Parent: [`TODO-0176: Keep backups and configuration consistent when a journal move fails`](TODO.md)

Acceptance: a failed move leaves the backups where the app looks for them, and an unreachable source is reported.

**Status (2026-12-28)**: The original problem is fixed. `change_diary_directory_inner_with_hook` copies the backups, publishes the database, saves the configuration, and only then removes the originals. These gaps are left:

1. **Wrong backups folder after a rollback (blocks closure).** `rollback_journal_move` (`crates/mini-diarium-core/src/config.rs`) restores the path but not the earlier `backups_folder`. If the destination has a journal with the same file stem (`diary.db` and `diary.sqlite`), the move assigns `diary.db.backups`, and the rollback keeps it. After a restart the app looks in `backups/diary.db.backups`, but the backups are in `backups/diary`. Reproduced on 2026-12-28 with a temporary test.
2. **Unreachable backups not reported (blocks closure).** `copy_backups_for_move` (`crates/mini-diarium-core/src/backup/relocate.rs`) returns `Ok(false)` for each `NotFound`. If `backups` is a junction or a symlink to a disconnected drive, the move succeeds without the backups and shows no error. Reproduced on Windows on 2026-12-28 with a temporary test.
3. **Configuration and memory can differ.** If the destination changed and the original file cannot be verified, `retire_move_originals` returns an error without a rollback. `config.json` then has the new folder, and the open session has the old one until the next start. Found by code reading only.
4. **Backup details lost on a retry.** If a move fails after it copied some snapshots but before it saved the manifest, the next try adopts those copies, and `merge_manifests` prefers the adopted records. The trigger and the verified mark are lost; the snapshots stay usable. Found by code reading only.

---

## TODO-0214-01: Protect journal files from the debug dump and key file writers

Parent: [`TODO-0214: Protect journal files from the debug dump and key file writers`](TODO.md)

Found on 2026-12-28 in the review for the closure of TODO-0138, by code reading.

- `write_dump` (`src-tauri/src/commands/debug.rs`) and `write_key_file` (`src-tauri/src/commands/auth/auth_slots.rs`) replace the selected file in place. Neither calls `ensure_safe_destination` (`src-tauri/src/commands/destination.rs`).
- The user must select the file and confirm the replacement in the save dialog. The filter of the debug dump is `.json`, so `config.json` is a possible selection. The loss of `config.json` also deletes the key of a local-only journal.
- `write_key_file` does not take the app state, which the check needs.

---

## TODO-0155-01: Finish the rename to Fenmark (Stage 1)

Parent: [`TODO-0155: Finish the rename to Fenmark (Stage 1)`](TODO.md)

**Status (2026-12-24)**: On 2026-12-24 the Microsoft Store catalog showed `Fenmark` and SourceForge showed `Fenmark (formerly Mini Diarium)`, so the listing name and Task 5.4 are done. The plan file is tracked in Git now.

Every name users see changes to **Fenmark** and the website moves to `fenmark.app`; internal identifiers (`com.minidiarium`, MSIX identity, Store ID, Flatpak/WinGet IDs, crate names) stay. Work runs on the branch `rebrand/fenmark` and follows the plan `docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md` (Milestones 1-7); background in `docs/explorations/2026-09-20-rebrand-name-shortlist.md` and `docs/explorations/2026-10-13-rebrand-identifiers-round-2.md`. Acceptance: the app UI (all locales), `productName`, installers (NSIS hook removes the old install, deb/rpm replace `mini-diarium`), Linux metadata, website, README and store listing titles show Fenmark; `mini-diarium.com` 301-redirects to `fenmark.app`; existing users keep their journals and preferences with no migration. Install-identifier renames (binary, cask, WinGet ID, Flatpak ID) and the repo rename are a separate follow-up plan. **Status 2026-11-16:** 0.8.0 shipped as Fenmark on every channel (GitHub, website, Flathub, WinGet, Homebrew, Microsoft Store package). Left: the Microsoft Store listing name (listing-only submission 12 waits for certification; it must publish before the 0.8.1 release, or CI deletes it), the SourceForge title (Task 5.4), CHANGELOG lines per store listing (Task 7.3), cleanup and final verification (Tasks 7.4-7.5). Task-level status is in the plan file, which is local only (`.git/info/exclude`).

---

## TODO-0195-01: Export large journals to PDF

Parent: [`TODO-0195: Export large journals to PDF`](TODO.md)

separate part of TODO-0193 (decision D3, finding F11 of the [exploration](../explorations/2026-12-23-large-plugin-imports.md)). `src/lib/pdf.ts` copies the complete HTML document for each PDF page, so the time grows with the square of the size; the finished PDF then goes to the backend as a list of numbers, and `print_entries` and `write_pdf_file` block the window. Acceptance: measure in the real app first; the work for one page does not grow with the journal; the PDF goes to the backend in parts and replaces the target only on success; progress and Cancel use the shared path of TODO-0193; page breaks and pictures look as before.

---

## TODO-0215-01: Find why search became about 20% slower in v0.7.5

Parent: [`TODO-0215: Find why search became about 20% slower in v0.7.5`](TODO.md)

**Source**: the release snapshots on the [benchmark page](https://fjrevoredo.github.io/mini-diarium/benchmarks/) (2026-12-28).

- v0.7.5 against v0.7.4 on the same machine: `search/no_match` 1.211, `search/all_match` 1.193. Neither value is noisy. Every other release step of `search/no_match` is within 3%.
- Later releases did not win it back for `search/no_match`. `search/all_match` became 6% faster in v0.11.0.
- Between the two tags, `crates/mini-diarium-core/src/search/`, the crypto sources and the versions in `Cargo.lock` are identical. So a different layout or inlining of the compiled code is a possible cause. It is not proved.
- First step: run `scripts/benchmark-pair.mjs` between commits of `v0.7.4..v0.7.5` (`git bisect`). Then compare the machine code of the search loop.

---

## TODO-0213-01: Keep the last pixels of rows and the calendar clear of the Linux scrollbar

Parent: [`TODO-0213: Keep the last pixels of rows and the calendar clear of the Linux scrollbar`](TODO.md)

Found in the code during [TODO-0212](TODO_EXTRA_ARCHIVE.md#todo-0212-01-tag-manager-delete-button-cannot-be-clicked-on-linux-453); not tested with a pointer. The overlay scrollbar takes the clicks in the last 21 px of a list that scrolls. These areas leave less space:

- `Sidebar.tsx`: `p-4` (16 px), so about 5 px of the next-month button and of the last calendar column. It scrolls when the window is too low for the calendar, or when a day has many entries (from 1024 px, the entry list of the day is also in the sidebar).
- `EntryTags.tsx` (tag menu), `SearchOverlay.tsx` (results) and `DailyHeadingsMenu.tsx`: rows with the full width, so the right end of a row does not react.
- `ImagePickerOverlay.tsx`: `p-3` (12 px), so about 8 px of the pictures in the last column.
- `EntryNavBar.tsx`: `overflow-x-auto` below 1024 px, when a day has more number buttons than fit. The horizontal scrollbar is at the bottom of the row, and the buttons are only about 24 px high, so it can cover most of each button. Test this area first.
- `.footer-chips` in `editor.css` (`EntryTags.tsx` and `EntryAttachments.tsx`): `max-height: 10vh` and no space at the right edge. When the chips need more height, the scrollbar can cover the remove button of a chip at that edge, as in TODO-0212. Test this area first too.

The rule and the two solutions are in [Frontend best practices](../best-practices/FRONTEND_BEST_PRACTICES.md#keep-controls-clear-of-the-overlay-scrollbar).

---

## TODO-0220-01: Finish the new save model and check it as a whole (#263)

Parent: [`TODO-0220: Finish the new save model and check it as a whole (#263)`](TODO.md)

**Source**: [discussion #263](https://github.com/fjrevoredo/mini-diarium/discussions/263) and the [design](../explorations/2026-10-12-save-model-redesign.md) (v5, all maintainer decisions made on 2026-10-13). This item is step K5 and the open parts of the visible save state.

**Released in 0.10.0** (PR #421): no write when nothing changed, ordered writes, and saves on a change of entry, day or journal, on the timeline, lock, restore, close and quit. A failed save keeps the draft and offers a retry.

**Left** (source read on 2026-12-31 at `fc9de13e`):

- [ ] **Timers (C3)** — idle 10 s, max-wait 30 s, as internal constants. Today `useEntryPersistence.ts` uses a 500 ms debounce without a max-wait.
- [ ] **Save when the window loses focus (C13)** — one save for the active entry, and none when nothing changed. It must also work when "Lock when the window loses focus" is off.
- [ ] **Visible save state (C12)** — add "Saved" and "Unsaved changes" to "Saving..." and "Changes were not saved", in all locales. Release it together with the timers, because a crash after a pause can then lose about 10 s of text and not 0.5 s.
- [ ] **Failed save on close or lock** — the plan in the discussion has "Keep editing", "Try again" and "Close without saving". Compare it with the current behavior and close the gap. A mandatory lock must not wait for the user.
- [ ] **User guide** — describe when the app saves, and how much text a crash can lose.

**Check of the complete feature** (after the parts above, in the real app):

- [ ] Reading, moving between days, opening the timeline and locking without an edit write nothing, and "Updated" does not change.
- [ ] Count the writes during continuous typing (about two each minute), after a pause (one) and while reading (none). Use a journal in a synced folder too.
- [ ] Each save moment works with unsaved text: entry, day, timeline, lock (manual, idle, OS session, focus loss), journal change, restore, close and quit.
- [ ] Windows: Win+L, app switch and sleep. macOS: lock, app switch and Quit. Linux: app switch and close. Record whether the window loses focus before the OS lock.
- [ ] Slow and failed saves on each path keep the text, and a cleared entry does not start a loop.
- [ ] Update discussion #263 after the release.

---

## TODO-0156-01: Remove the temporary Fenmark rename bridges (rebrand plan Milestone 6)

Parent: [`TODO-0156: Remove the temporary Fenmark rename bridges (rebrand plan Milestone 6)`](TODO.md)

4–8 weeks and a few releases after the first Fenmark release (TODO-0155), remove: the NSIS `NSIS_HOOK_PREINSTALL` in `src-tauri/windows/hooks.nsh` (and `installerHooks` in `tauri.conf.json`) that uninstalls the old "Mini Diarium" install; the legacy `Documents/Mini Diarium` fallback in `config::default_journal_dir` (`LEGACY_JOURNAL_FOLDER_NAME`, its `is_dir` parameter, its tests, and the note in `website/docs-src/00-getting-started.md`); the `about.formerlyName` note in all locales and `AboutOverlay.tsx`; the "formerly Mini Diarium" wording in `tauri.conf.json` `longDescription` and the metainfo description. The website keeps its permanent "formerly Mini Diarium" footer line and the JSON-LD `alternateName` (decision 2026-12-11). Keep the `mini-diarium.com` 301 redirect in `website/nginx.conf` for at least a year. Keep deb/rpm `conflicts`/`replaces`/`obsoletes` until Stage 2 renames the package.

---

## TODO-0175-01: Offer a short "Undo" after an entry is deleted

Parent: [`TODO-0175: Offer a short "Undo" after an entry is deleted`](TODO.md)

deleting an entry asks for confirmation, then the entry is gone unless a backup holds it (`delete_entry_inner` in `src-tauri/src/commands/entries.rs` takes no snapshot). Show an "Undo" action for a short time that restores the entry with its tags, images and attachments. No trash folder. The deleted text must not reach the disk unencrypted, and the undo option ends when the journal locks.

---

## TODO-0222-01: Let new users choose the language before they create a journal (#473)

Parent: [`TODO-0222: Let new users choose the language before they create a journal (#473)`](TODO.md)

**Source**: a [comment on issue #473](https://github.com/fjrevoredo/mini-diarium/issues/473#issuecomment-8258201790) (2026-12-31, Windows 10). The same issue also asks for a portable version and tables. This item does not cover them.

**Evidence** (source of v0.12.0, not tested in the running app):

- `DEFAULT_PREFERENCES.language` in `src/state/preferences.ts` is always `en`. Nothing reads the system language.
- The only language control is in `PreferencesGeneralTab.tsx`. `MainLayout` mounts Preferences, and it shows only after a journal is open.
- `JournalPicker`, `PasswordCreation`, `PasswordPrompt` and `PreAuthTools` have no language control. The native **Preferences...** menu item has no effect there, because only `MainLayout` listens for `menu-preferences`.
- The result: a new user reads the password and key screens in English, whatever language they use.

**Notes**:

- Map system language tags to the codes in `AVAILABLE_LOCALES`, for example `de-AT` to `de`. Decide what to do with variants that have no exact match, such as `pt-PT` and `zh-TW`.
- Preferences are saved in `localStorage` only after a change. A user who never changed a setting has no saved language, so an update must not treat them as a new installation without a decision.
- A language selected before unlock must stay after the journal opens, and the native menu must follow it.
- Show each language by its native name.
- Check which value the WebView reports as the system language on Windows, macOS, Linux and Flatpak before you depend on it.

---

## TODO-0223-01: Make the "add entry" button easy to find

Parent: [`TODO-0223: Make the "add entry" button easy to find`](TODO.md)

**Source**: an answer to the user survey (December 2026). The user could no longer find a way to add a second entry for a day and thought that the function was removed. Their version and window size are not known, so the cause is not confirmed.

**Evidence** (source of v0.12.0, not tested in the running app):

- Up to v0.10.1, `+` was always above the editor. Commit `13fd4b7d` (#408, v0.11.0) moved it. From 1024 px, `EntryNavBar.tsx` puts it in the sidebar below the calendar. In a narrower window it stays above the editor.
- The button is a small grey `+` without a text label. It is disabled and faint while the open entry has no body text, image or attachment. A title alone is not enough. Only the tooltip says why.
- `docs/USER_GUIDE.md` ("Multiple Entries Per Day") says that the bar is above the editor and stays hidden on a day with one entry. Both are wrong for v0.12.0.
- `website/docs-src/01-writing-entries.md` explains `+` but does not say where it is.

**Notes**:

- Decide if the button needs a text label, a place near the editor, or both.
- Decide if an entry with only a title must block a new entry.
- Check a wide but low window, where the calendar can push the button out of view.

---

## TODO-0224-01: Let users change the size of an image in an entry

Parent: [`TODO-0224: Let users change the size of an image in an entry`](TODO.md)

**Source**: two answers to the user survey and one message in the feedback form (December 2026 and January 2027). One user also wants to show a photo beside the text. This item does not cover that.

**Evidence** (source of v0.12.0, not tested in the running app):

- `resizeAndEmbedDataUrl` in `DiaryEditor.tsx` makes an image smaller when it is added, to at most 1200 px on the longer side. There is no control to change the size after that.
- `AlignableImage.ts` puts the image in a `<figure>` for the alignment. Its `parseHTML` reads only `src`, `alt` and `title` from that format, so a saved width would be lost when the entry loads.
- `sanitize-html.ts` already permits `width` and `height` on `img`.

**Notes**:

- Change only the display size. The stored image must stay the same, because one stored image can be used in more than one entry.
- Keep the alignment, and limit the size to the width of the editor.
- Decide what the Markdown export does, because standard Markdown has no image size. Check PDF and JSON exports and imports.
- A locked entry must not permit a size change.

---

## TODO-0168-01: Add an optional 12/24-hour time format override

Parent: [`TODO-0168: Add an optional 12/24-hour time format override`](TODO.md)

Today every displayed time (entry created/updated timestamps via `src/lib/dates.ts`, backup times in `BackupsPanel.tsx` and `BackupInspectDialog.tsx`) follows the interface language locale, so English always shows 12-hour time; only the Insert timestamp popup (`TimestampOverlay.tsx`) has its own 12h/24h choice. Add a Preferences → General setting "Time format" with three values: **Follow language** (default, today's behavior), **12-hour**, **24-hour**. When set to an override, pass `hourCycle` (`h12`/`h23`) to every time-formatting call; when it is "Follow language", pass nothing so the locale decides. Store it in `localStorage` per the settings taxonomy ADR. Decided 2026-12-09: the Insert timestamp popup uses the new setting as its default format. When the setting is 12-hour or 24-hour, the popup opens with that format (the existing `timestampFormat` preference is synced when the setting changes); the user can still pick the other format in the popup. When the setting is "Follow language", the popup keeps its current remembered choice. Update `website/docs-src/07-preferences.md`, the CHANGELOG, and all locale files.

---

## TODO-0169-01: Add an `insert` plugin type and a local-time function

Parent: [`TODO-0169: Add an insert plugin type and a local-time function`](TODO.md)

**Status (2026-12-24)**: `PluginKind` is in `crates/mini-diarium-core/src/plugin/mod.rs`.

First slice of TODO-0013. Decisions and evidence: [exploration](../explorations/2026-12-09-entry-context-line-plugin.md) (D1-D3). Add `@type: insert` plugins with `fn insert(ctx)` and the header keys that TODO-0187 added (a new `PluginKind` in `plugin/mod.rs`); Fenmark passes a `ctx` map (local date, local time, hour, month, UTC offset) and inserts the result at the cursor from a toolbar button that lists insert plugins (same pattern as Insert timestamp). Output is **plain text only**: escape it, and split `\n` into paragraphs; no HTML. Add a `now_local()` host function for all plugin types (today `now_rfc3339()` is UTC only). Weather and live location stay out: they need the network, which is a non-negotiable. Ship an official example plugin in `docs/user-plugins/` that prints the meteorological season, a fixed location string, and the time. Update `website/docs-src/06-plugins.md`, the CHANGELOG, and the locale files.

---

## TODO-0166-01: Let any registered credential authorize key-file registration and auth-method removal

Parent: [`TODO-0166: Let any registered credential authorize key-file registration and auth-method removal`](TODO.md)

Follow-up to TODO-0165 (DEC-004 in its plan). `register_keypair` and `remove_auth_method` still require the current password, but since TODO-0165 a key-file holder can set a new password first, so those gates are friction, not a security boundary. Make both commands accept fresh proof of any registered credential for the active journal (password or key file), keep the last-slot guard and the Require All Authentication Methods rules, and update `SECURITY.md` and the `security-stance` skill to remove the documented asymmetry. Acceptance: each command succeeds with fresh proof of either registered credential, refuses a stale session, an unregistered key and a wrong password, and leaves all slots unchanged on refusal.

---

## TODO-0135-01: Decide how attachments travel in structural exports (ADR)

Parent: [`TODO-0135: Decide how attachments travel in structural exports (ADR)`](TODO.md)

**Status (2026-12-24)**: Markdown exports write the attachment files to an `assets/` folder, so JSON is the main gap. TODO-0117 is done: export plugins get the attachment list, but not the contents.

review findings R-07 and R-12 (scope note) ([internal review](../explorations/2026-10-09-release-0.7.3-0.7.4-internal-review.md)). JSON export lists only `{ name, mime_type, byte_size }` for attachments, and JSON import strips attachment refs, so a user who keeps a JSON export as the only copy of the journal has no attachment contents. The UI does not warn. Acceptance: an ADR in `docs/decisions/` records (1) the attachment scope: why the feature is in core, the 20 MB cap, and the save-a-copy-only stance, and (2) how attachments travel in structural exports (base64 inside the JSON, or a sibling folder with a manifest), with the import contract that follows; until the ADR is implemented, the export dialog shows a warning when the selection includes attachments and the chosen format cannot carry them (localized, with a test); `website/docs-src/05-export.md` matches. Related: TODO-0117 (Rhai exporters) should follow the same decision.

---

## TODO-0145-01: Map all backend error strings to translated messages

Parent: [`TODO-0145: Map all backend error strings to translated messages`](TODO.md)

**Status (2026-12-24)**: TODO-0139 is merged into this item. On 2026-12-24 none of the seven strings had a pattern in `src/lib/errors.ts`. The i18n key `errors.backgroundTaskFailed` exists. `Attachment file name is not valid` is now at `src-tauri/src/commands/attachments.rs:49`.

found in the final review of the 0.7.5 batch. `ensure_journal_selected` returns `"No journal selected"` (`src-tauri/src/commands/auth/mod.rs`) and `run_blocking` returns `"Background task failed"` (`src-tauri/src/commands/mod.rs`); neither is in `src/lib/errors.ts`, so the user sees raw English or the generic fallback in every locale. Acceptance: both strings are matched in `mapTauriError` with new i18n keys present in all locales (`bun run validate:locales` passes); `src/lib/errors.test.ts` covers both; the attach, restore and plugin export call sites show the mapped text; no raw backend string reaches the UI for these two cases. Related: TODO-0147 adds the i18n key `errors.backgroundTaskFailed`; reuse it for `"Background task failed"`.

**From TODO-0139 (Tie backend error strings to the frontend error mapping)**: review finding R-13 (errors) ([internal review](../explorations/2026-10-09-release-0.7.3-0.7.4-internal-review.md)). `src/lib/errors.ts` matches backend strings with regexes, and no test ties those regexes to the Rust strings, so a reworded backend message falls back silently. Five attachment validation strings have no mapping and reach the UI as untranslated English: `Attachment name is empty`, `Attachment name is too long`, `Attachment name must be a file name, not a path`, `Attachment name contains control characters` (core, `db/queries/attachments/storage.rs:29-45`), and `Attachment file name is not valid` (`src-tauri/src/commands/attachments.rs:56`). The review counted three. Acceptance: all five strings are mapped and localized; a cross-language test fails when a mapped Rust error string (named constants such as `JOURNAL_TOO_NEW` first) no longer matches its `errors.ts` pattern. `JOURNAL_TOO_NEW` is `pub(crate)` in `compat.rs`, so the test needs a way to reach it (for example a Rust test in core that reads `src/lib/errors.ts`, or a constant exported for this purpose). A structured `{ code, message }` error contract for new commands is out of scope here and needs its own exploration.

---

## TODO-0141-01: Word-count recalculation must read inside its write transaction

Parent: [`TODO-0141: Word-count recalculation must read inside its write transaction`](TODO.md)

**Status (2026-12-24)**: The cleanup half is fixed: `delete_blank_entry` (`crates/mini-diarium-core/src/db/queries/entries/delete.rs`) checks and deletes in one write transaction. No two-connection test was found for it.

external review of TODO-0133 (not caused by it). `delete_entry_if_empty_inner` (`src-tauri/src/commands/entries.rs`) decides that an entry is empty *before* the delete transaction opens, so another connection can save content or add an attachment in between and cleanup then deletes it. `recalculate_all_word_counts` (`crates/mini-diarium-core/src/db/queries/entries/recalculate.rs`) reads content and lock flags before its transaction in the same way. Move the emptiness / lock checks inside the `with_write_transaction` unit (re-check the row there) and add two-connection regression tests that interleave a save or attachment add between check and write. Constraint to keep: a locked entry still returns `Ok(false)` from cleanup, never an error.

---

## TODO-0128-01: Update the Flatpak to GNOME runtime 51

Parent: [`TODO-0128: Update the Flatpak to GNOME runtime 51`](TODO.md)

the Flathub test build for PR #25 ([comment](https://github.com/flathub/io.github.fjrevoredo.mini-diarium/pull/25#issuecomment-6071770387)) reported `runtime-update-available-to-org.gnome.Platform-51`: the manifest targets a GNOME runtime with a newer release available. Warnings may become errors later. Acceptance: decide whether to bump the runtime in the Flatpak manifest, verify the build and app still work on the new runtime, and record the outcome in the Flathub PR or the linked TODO notes.

---

## TODO-0094-01: Debug dump for a locked journal

Parent: [`TODO-0094: Debug dump for a locked journal`](TODO.md)

`generate_debug_dump` requires an unlocked journal, so the most common support case ("I can't unlock") is exactly the one that cannot produce a dump. The data side is largely solved: `db::peek_auth_slot_types(path)` already reads slot types, labels, and the `require_all_auth` flag from a locked journal file without a key, and the app/OS/config/backup/log sections of the dump need no DB handle at all. What is missing is a pre-auth UI entry point — the Advanced tab lives behind the unlock screen. Acceptance: a locked journal can produce a reduced dump (no `content_counts`, no entry stats, no `db_schema_version` beyond what a peek can read), reachable from the unlock screen; the reduced dump passes the same privacy gate as the full one (no key material, no user-chosen string, no path shape), and both docs pages state which fields the reduced form omits.

---

## TODO-0157-01: Write the Stage 2 install-identifier rename plan (Fenmark)

Parent: [`TODO-0157: Write the Stage 2 install-identifier rename plan (Fenmark)`](TODO.md)

follow-up to TODO-0155. Plan, with the `manual-planning` skill, the rename of the identifiers that Stage 1 kept: binary `mini-diarium(.exe)`, Homebrew cask token, WinGet ID `fjrevoredo.MiniDiarium`, Flatpak ID `io.github.fjrevoredo.mini-diarium` (Flathub end-of-life + rename flow), deb/rpm package names, and the SourceForge project. Background: `docs/explorations/2026-10-13-rebrand-identifiers-round-2.md`. Never change `com.minidiarium` (app data dir) or the MSIX identity / Store ID. The repo rename is Stage 3.

---

## TODO-0149-01: Fix the flaky Security auto-lock test in `PreferencesOverlay.integration.test.tsx`

Parent: [`TODO-0149: Fix the flaky Security auto-lock test in PreferencesOverlay.integration.test.tsx`](TODO.md)

the test `persists Security auto-lock changes immediately and closes via close button only` (`src/components/overlays/preferences/PreferencesOverlay.integration.test.tsx`, starts at line 81) failed one time during `bun run pre-commit` on 2026-10-11 and passed on the next run, with no code change (seen in the TODO-0147/TODO-0148 self-check; not related to that work). Acceptance: the cause is found (for example leaked `localStorage` or signal state from an earlier test, or a sync assertion after an async state update); the test is fixed so it does not depend on run order or timing; repeated runs of the file (for example `--repeat` or a loop of 20 runs) pass every time.

---

## TODO-0137-01: Correct the stale facts in `PHILOSOPHY.md` Part II

Parent: [`TODO-0137: Correct the stale facts in PHILOSOPHY.md Part II`](TODO.md)

**Status (2026-12-24)**: On 2026-12-24 the schema was v16 (the file says v13). `ExportPlugin::export` takes an `ExportHandle` and returns `Result<(), String>`.

review finding R-12 ([internal review](../explorations/2026-10-09-release-0.7.3-0.7.4-internal-review.md)). **Needs explicit maintainer approval before any edit to `PHILOSOPHY.md`.** The file says schema v13 (it is v14), shows an `ExportPlugin` signature without the tags and attachments parameters or the `ExportOutput` return type, and says "8 signal modules" in `src/state/`. Reviewers use this file as a yardstick. Acceptance: the facts are correct, and counts and signatures are replaced with pointers to the source so they cannot go stale again; the attachment scope note belongs to the TODO-0135 ADR, and this item only links to it.

---

## TODO-0177-01: Test "Open backups folder" and "Open plugins folder" on a real Flatpak build

Parent: [`TODO-0177: Test "Open backups folder" and "Open plugins folder" on a real Flatpak build`](TODO.md)

on Flatpak, both buttons now use the `OpenDirectory` portal call (`src-tauri/src/portal.rs`). It is tested against fake portals only. Run the two folder steps of the checklist in `docs/FLATPAK_MAINTENANCE.md` on a Linux desktop. Acceptance: both buttons open the folder; then remove the `plugins.flatpakHint` text from the plugins panel and all locales, and the note about the button in `website/docs-src/06-plugins.md`.

---

## TODO-0067-01: Scope or remove `index.html`'s global `button:hover` fallback rule

Parent: [`TODO-0067: Scope or remove index.html's global button:hover fallback rule`](TODO.md)

`index.html`'s FOUC-prevention `<style>` block contains a project-authored, unscoped `button:hover { background-color: #2563eb; }` rule that matches every native `<button>` in the app by tag name; this rule was masking TODO-0066's `hover:bg-hover` compilation bug (a class-selector hover rule now correctly out-specificities it wherever a real theme-token hover class is present), but it remains a global fallback that could mask future styling bugs the same way and shows an unintended blue flash on any button with no theme-token hover class of its own; audit every button in the app has adequate intentional hover styling, then either scope this rule to only the buttons that actually need it or remove it entirely

---

## TODO-0038-01: Legacy `require_all_auth` Config Removal

Parent: [`TODO-0038: Remove legacy require_all_auth config migration`](TODO.md)

**Approval gate**: requires maintainer sign-off on the release boundary before any code is deleted. Do not execute this task speculatively.

**Background**: the `require_all_auth` setting was migrated from `config.json` (`JournalConfig.require_all_auth`) to `db_settings` in schema v6 (2026-05-settings-storage-taxonomy decision). The live DB-settings-backed path already works. The legacy config field and its migration function (`migrate_require_all_auth_to_db`) are kept until the release boundary is confirmed so users upgrading from older versions are not stranded.

**Steps**:

1. Get maintainer approval for the exact release boundary (which version this ships in) and the CHANGELOG wording.
2. **Red**: add a regression test that loads a legacy `config.json` containing `require_all_auth: true`, performs an unlock, and asserts the value was migrated to `db_settings` — confirm this test passes *before* any deletion.
3. Remove `JournalConfig.require_all_auth` and `JournalInfo.require_all_auth` from the Rust structs.
4. Remove `set_journal_require_all_auth` and its call sites.
5. Remove `migrate_require_all_auth_to_db` and its call sites (check all open paths in `schema/open.rs`).
6. Remove the corresponding frontend type field from `src/lib/tauri.ts` and any reference in `JournalPicker.test.tsx`.
7. Remove the temporary regression test from step 2 only if it is no longer meaningful after deletion; keep any replacement test that validates the DB-backed policy.
8. Update CHANGELOG with the cleanup note.

**Validation**:
```
cargo test auth
bun run test:run
bun run type-check
```

---

## TODO-0153-01: Decide on three-form plural support for Russian (`_few`)

Parent: [`TODO-0153: Decide on three-form plural support for Russian (_few)`](TODO.md)

the app picks `_one` only when `count === 1` and `_other` for every other count, so Russian counts such as 2–4 and 22–24 render the genitive-plural form (`stats.day_other` → "2 дней", not "2 дня"). Decide whether to support CLDR plural categories (for example `_few` / `_many` keys selected with `Intl.PluralRules`) without breaking the existing `_one` / `_other` locales and `validate:locales`. Acceptance: a recorded decision; if adopted, Russian count strings render the correct form for 1, 2–4, 5–20, and 21, and locales without the extra keys keep working. Context: [TODO-0151-01](TODO_EXTRA_ARCHIVE.md#todo-0151-01-russian-locale-integration-checklist) "Known limitation".

---

## TODO-0118-01: Attachments larger than 20 MB via chunked encryption

Parent: [`TODO-0118: Attachments larger than 20 MB via chunked encryption`](TODO.md)

attachments share the 20 MB `MAX_STORED_BLOB_BYTES` cap with images because each file is read, encrypted, and stored as one AES-256-GCM blob in memory. Larger videos need chunked/streamed encryption (per-chunk nonces, a chunk table or chunked BLOB layout, streaming save-a-copy). Acceptance: a design note, a schema change with migration, memory use bounded independent of file size, and tests for chunk tampering and truncation.

---

## TODO-0119-01: Show and preview attachments in the app

Parent: [`TODO-0119: Show and preview attachments in the app`](TODO.md)

**Status (2026-12-24)**: TODO-0120 (previews) is merged into this item.

v1 (TODO-0114) only supports saving a decrypted copy. An in-app viewer would need decrypted bytes in the WebView (blob URLs or a custom protocol), which requires a CSP review (`object-src 'none'`, `media-src`) and a no-plaintext-on-disk guarantee. Acceptance: a recorded design decision; if built, no temporary plaintext files and the CSP change reviewed against the network-isolation stack.

**From TODO-0120 (Previews for non-image attachments)**: attachment chips show only a type icon, name, and size. Consider encrypted thumbnails (first PDF page, a video frame) generated locally, stored like image thumbnails. Acceptance: previews generated without network or external binaries, stored encrypted, and backfilled lazily.

---

## TODO-0013-01: Text Input Extension Point

Parent: [`TODO-0013: Text input extension point`](TODO.md)

**Status (2026-12-24)**: only local plugins are in scope. The LLM tier below needs the network, which the project does not permit, so it is rejected. The rest is background.

**Priority**: Medium | **Complexity**: High | **Files**: TBD (see `docs/archive/text-input-extension-design.md`)

Allow users to augment text entry with pluggable text-generation sources: LLM endpoints (Ollama, OpenAI-compatible APIs), dictation (Web Speech API), and custom Rhai scripts.

**Design**: Fully documented in [`docs/archive/text-input-extension-design.md`](../archive/text-input-extension-design.md). Two-tier architecture: Tier 1 (Rhai scripts via existing plugin system, `@type: text-input`), Tier 2 (frontend JS built-ins for LLM endpoint + dictation).

**Deferred because**: Too large for current release; design work preserved for future implementation.

**Privacy constraints**: All network calls are opt-in and user-configured; no implicit telemetry; LLM endpoint URL/key stored only in `localStorage` preferences.

**Key requirements**:
- Rhai tier: `fn generate(prompt)` / `fn generate(prompt, context)` → string; opt-in `@permissions: read-context`
- Built-in LLM tier: OpenAI-compatible HTTP POST to user-specified URL; supports Ollama and cloud APIs
- Built-in dictation tier: Web Speech API (no network)
- UI: Toolbar button in EditorToolbar → TextInputOverlay; Preferences section for LLM config
- 2 new Tauri commands: `list_text_input_plugins`, `run_text_input_plugin`

**Testing**: Rhai unit tests; frontend overlay tests; LLM tier mock tests; dictation manual-only

---

## TODO-0018-01: Sync tool integration

Parent: [`TODO-0018: Sync tool integration`](TODO.md)

allow users to point their journal directory at a folder managed by Dropbox, Google Drive, Syncthing, or similar tools; the app should detect when `diary.db` is modified externally while locked (file-system watcher or mtime check on unlock) and prompt the user to reload; document the supported workflow in the UI and guard against opening a partially-synced (in-progress) file; note that the app never initiates any network calls — sync is entirely delegated to the external tool

---

## TODO-0085-01: Open-core M4b — record the contribution and relicensing posture

Parent: [`TODO-0085: Open-core M4b — record the contribution and relicensing posture`](TODO.md)

**Status (2026-12-24)**: TODO-0084 is done.

update `CONTRIBUTING.md` to state that premium features belong in a separate product and repository, and record whether future relicensing of the open core is intended; introduce a CLA only if that recorded decision requires one. Acceptance: contributors can find the product boundary and contribution terms in-repo, the decision is captured in the M4 ADR or a linked ADR, and no CLA is added without an explicit relicensing rationale. Depends on TODO-0084. See [OPEN_CORE_STRATEGY.md §9 step 5 and §10, M4](../OPEN_CORE_STRATEGY.md#10-open-core-extraction-roadmap).

---

## TODO-0086-01: Open-core M4c — decide how to protect the name Fenmark

Parent: [`TODO-0086: Open-core M4c — decide how to protect the name Fenmark`](TODO.md)

**Status (2026-12-24)**: The product name is Fenmark now, so the audit covers "Fenmark". TODO-0084 is done.

audit the current trademark/name-protection status for "Mini Diarium" and "MiniDiarium+", choose and record the appropriate registration or defensive-use action with jurisdiction and owner, and preserve the distinction between trademark protection and the MIT code license. Acceptance: a dated decision record and evidence/reference to the chosen action exist; any filing or external legal step is explicitly maintainer-approved and tracked without storing confidential details in the repository. Depends on TODO-0084. See [OPEN_CORE_STRATEGY.md §10, M4](../OPEN_CORE_STRATEGY.md#10-open-core-extraction-roadmap).

---

## TODO-0206-01: Markdown export with pictures on Flatpak

Parent: [`TODO-0206: Markdown export with pictures on Flatpak`](TODO.md)

- `Output::add_asset` (`crates/mini-diarium-core/src/export/output.rs`) makes a folder next to the selected file. A file grant of the document portal refuses this.
- A script showed that a folder grant permits a temporary file with rename, `mkdir assets`, files in it and a folder rename. So the Flatpak version can ask for a folder and a file name.
- The folder dialog does not ask before it replaces a file, so the app must ask.
- Test in a real Flatpak build with default permissions, with a picture and with an attachment.
