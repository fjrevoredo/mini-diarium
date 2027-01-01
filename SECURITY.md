# Security Policy

> **Note**: Fenmark is a hobby project maintained in my spare time. While I take security seriously, I can't provide enterprise-level guarantees or rapid response times. Use this software at your own risk.

## Supported Versions

Only the latest release is actively supported with security fixes.

| Version | Supported |
| ------- | --------- |
| [Latest release](https://github.com/fjrevoredo/mini-diarium/releases/latest) | Yes |
| Any older release | No |

## Reporting Vulnerabilities

If you discover a security vulnerability, **please do not open a public issue**. Instead, report it privately via:

- Email (check GitHub profile for contact)
- GitHub Security Advisories (https://github.com/fjrevoredo/mini-diarium/security/advisories/new)

**What to expect:**
This is a hobby project maintained in my spare time. I'll do my best to respond and fix security issues promptly, but I can't guarantee specific timelines. Critical vulnerabilities affecting user data will be prioritized. For non-critical issues, fixes may take longer depending on complexity and my availability.

If you don't hear back within a couple weeks, feel free to send a follow-up reminder.

---

## Threat Model

Fenmark is designed to protect diary content against a specific, well-defined threat: **an attacker who obtains a copy of your diary file** (e.g. from a stolen device, a compromised cloud sync folder, or a backup). In that scenario, the attacker cannot read your writing. Some details of the file are not encrypted (see "Details that are not encrypted").

### Protected against

- **Offline file access** — reading `diary.db` directly does not show your writing. Every entry field (title, body) is encrypted with AES-256-GCM using a fresh random nonce. Fenmark never writes the master key in plaintext to any of its files. The operating system can still copy process memory to disk while the diary is unlocked (see "Swap, hibernation, and crash dumps" below).
- **Password guessing at rest** — the key derivation uses Argon2id (memory=64 MiB, iterations=3, parallelism=4), which is deliberately expensive to brute-force. This exceeds OWASP 2023 minimums.
- **Guessing a key file** — a key file holds a random 256-bit private key, so an attacker cannot guess it the way they can guess a weak password. This does not cover an attack on the X25519 algorithm itself (see "A break of X25519" below).
- **Multi-credential compromise** — each authentication method (password or key file) stores its own independently wrapped copy of the master key. Revoking one method does not affect others and does not require re-encrypting any diary content.
- **Long-lived keys after lock** — locking the diary closes the session and overwrites the master key that it held. If a backup starts at lock, its background task keeps the key until that backup ends, then overwrites it. This is a best-effort measure that shortens exposure. It does not prove that no trace of a key stays in memory (see "Memory handling").

### Not protected against

- **A running session on your device** — while the diary is unlocked, decrypted content and the master key exist in process memory. An attacker with local code execution or physical access to an unlocked, running session can read diary content. Locking the diary mitigates this; full mitigation requires OS-level memory protection outside the app's control.
- **Swap, hibernation, and crash dumps** — the operating system can write process memory to a swap or page file, a hibernation file, or a crash dump. Those files can then hold the master key, your password, or decrypted text, and they can outlive the session. Locking the diary does not remove data that is already in them. Fenmark does not lock its memory against swapping. Use full-disk encryption that also covers swap and hibernation: BitLocker on every drive that holds a page file, FileVault on macOS, or LUKS on Linux with encrypted swap. It protects those files on a device that is powered off or hibernated, not on a running one.
- **Malicious software on your device** — Fenmark does not defend against keyloggers, screen capture malware, or processes that can read another process's memory (e.g. via `ptrace`). Protect your device first.
- **Compromise of your sync provider** — if you store `diary.db` in a cloud-sync folder, the sync provider sees only the encrypted file. However, if the sync provider is also used to sync your key file or is an attack vector for modifying files on your device, that threat is outside the app's scope.
- **Coercion or credential theft** — if an attacker can observe you typing your password or steal your key file from an unlocked device, the encryption offers no protection.
- **A break of X25519, if a key file is registered** — key-file slots use X25519, a 256-bit elliptic curve. In December 2026, US agencies [asked for a fast move](<https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4687735/usg-follow-up-joint-statement-on-post-quantum-cryptography/>) away from elliptic curves other than P-384 and P-521, because new mathematical findings put them at risk. The statement does not name X25519, but X25519 is in that group. The journal file stores the public keys, so an attacker who can break X25519 needs only a copy of the journal or of a backup, not your key file. A strong password does not help, because each method wraps the same master key separately. Require All Authentication Methods does not help either, because the app enforces it and the encryption does not. An update cannot protect copies that somebody already has. Removing a key file is not enough either: older copies and backups keep its slot, and they hold the same master key as the current journal until you replace the encryption key. Journals that never had a key file are not affected, because password and local-only slots use no public-key cryptography. The agencies have not published an attack, and on December 2 they saw [no "immediate and widespread threat"](<https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/article/4662453/joint-statement-from-oncd-nsa-and-cisa-on-recent-advances-in-cryptographic-and/>). Treat this as a precaution for writing that must stay private for many years. To remove the exposure, follow [Stop using a key file](https://fenmark.app/docs/preferences/#stop-using-a-key-file). A replacement for X25519 key files is tracked as TODO-0221.
- **Changes to your journal file or `config.json`** — someone who can modify your journal file or `config.json` on your device can change authentication settings, such as turning off Require All Authentication Methods. The encryption protects the content of a copy, not the file against changes.
- **A copied key file can replace your password** — every registered credential has the same authority over the journal. Anyone who holds a registered key file can unlock the journal and set a new password with it (Preferences → Security → Change Password), so they can lock out an owner who only knows the password. The password checks on adding a key file and on removing an authentication method are friction, not a security boundary, against a key-file holder: they can set a new password first. Tracked as TODO-0166. If you think a key file was copied, remove it from Preferences → Security at once. Snapshots taken before a password replacement keep your original password. This replacement is refused while Require All Authentication Methods is on.

---

## Cryptographic Architecture

Each diary is protected by a **random 256-bit master key** generated at creation time. The master key encrypts all entries, and Fenmark never writes it to its files in plaintext. Instead, it is wrapped once per registered authentication method and stored in the `auth_slots` table.

**Password strength is your responsibility.** The app accepts any non-empty password (minimum 1 character) and provides a visual strength indicator to guide your choices. Argon2id with 64MB memory and 3 iterations provides strong protection against offline attacks regardless of password length. However, weak passwords remain vulnerable to determined attackers with sufficient resources. We strongly recommend using a strong password (12+ characters with a mix of letters, numbers, and symbols) to ensure your encrypted diary remains secure.

### Entry encryption

Every entry title and body is encrypted separately with **AES-256-GCM**. Each encryption call draws a fresh 12-byte nonce from the OS random source (`OsRng`), so nonces are never reused across writes. The list of daily headings is encrypted in the same way and is stored only in the journal file.

### Password authentication

Password slots derive a wrapping key via **Argon2id** (m=65536 KiB, t=3, p=4) followed by **HKDF-SHA256** with a fixed context string, then wrap the master key with AES-256-GCM. The slot stores a versioned header (format, KDF identifier, Argon2 parameters, and a random salt) and the ciphertext; the whole header is bound to the ciphertext as AES-GCM associated data, so a changed parameter fails authentication. The password is never stored, and the slot holds no password hash. Slots written by older versions are still read, and are rewritten in the current format the next time the journal is unlocked with that password.

Changing your password re-derives and re-wraps the master key only. Entry ciphertext is untouched. To replace the master key itself, use **master-key rotation** (Preferences → Security → Replace Encryption Key): after fresh proof of a registered credential, Fenmark takes a backup, generates a new random master key, re-encrypts every encrypted column with it, re-wraps every authentication slot, and records a key generation counter, all in one database transaction. Snapshots taken before a rotation keep the old master key; a whole-journal restore refuses them (and snapshots whose password slot uses an older format), while per-entry restore still reads them with a credential they accept. A password can also be replaced with fresh proof of a registered key file: the key file must unwrap its slot to the exact master key of the open session (compared in constant time), and the new password then re-wraps that key in the existing password slot. The policy check fails closed: the replacement is refused while Require All Authentication Methods is on, or when that setting cannot be read.

### Key-file authentication

Key-file slots use **X25519 ECDH** with an ephemeral sender key, derive a wrapping key via **HKDF-SHA256**, and wrap the master key with AES-256-GCM. The private key never leaves your device; only the corresponding public key is stored in the database. Each wrap uses a fresh ephemeral keypair, so the stored blob is unlinkable across wrapping operations. The protection of these slots depends on X25519, which is at risk (see "A break of X25519" under [Not protected against](#not-protected-against)).

### Memory handling

Fenmark uses the `zeroize` crate to overwrite the key buffers that it owns when they are dropped, on success and on error paths. This covers derived wrapping keys, the auth structs that hold credentials, the master key returned from an unwrap operation (`SecretBytes`), and the session key (`Key`). The AES-GCM cipher state that is built for each operation is overwritten in the same way.

This reduces the number and the lifetime of key copies. It is not a guarantee that memory holds none. The compiler can leave temporary copies on the stack or in registers when it moves a value, and those are not overwritten. The same is true for some short-lived copies of the key-file and device-key bytes. Decrypted entries are ordinary application memory, and the text shown in the editor is under the control of the system WebView. Copies that the operating system wrote to disk are out of reach (see "Swap, hibernation, and crash dumps").

---

## Operational Security

- **Offline only** — the app makes no network requests. No data is transmitted to any server by the app at any point. One case depends on your choice: if you put a journal or its backup folder on a network drive, a mounted share or a cloud-synced folder, the operating system or your sync software sends those files over the network. Fenmark does not start, configure or see that connection. The About screen and onboarding tour surface links to GitHub and documentation, and the planned link to the plugin catalog on the website works in the same way; clicking these hands the URL to the OS, which opens your system browser. Fenmark itself makes no network call — the browser's connection is independent and outside the app's scope.
- **Defense-in-depth WebView isolation** — multiple layers prevent the embedded WebView from making outbound network requests: strict CSP (`connect-src 'self' ipc: http://ipc.localhost`; `worker-src`, `child-src`, `frame-src`, `object-src`, `form-action`, `manifest-src` all `'none'`); a document-start init script that nulls `RTCPeerConnection`, `WebTransport`, `Worker`, `SharedWorker`, `navigator.serviceWorker`, `navigator.sendBeacon`, `navigator.connection`, and `window.open` in all frames; `on_navigation` that blocks any non-app URL; and `on_new_window(Deny)` that blocks popup creation on all platforms. `fetch`/`XMLHttpRequest`/`WebSocket`/`EventSource` remain available for Tauri IPC and local app/runtime communication, with outbound access constrained by CSP and platform handlers. Windows builds additionally register a `WebResourceRequested` COM handler; macOS builds register a `WKContentRuleList` content-blocking rule.
- **Local storage only** — diary content lives in a single SQLite file. Preferences are stored in `localStorage` (non-sensitive display settings only). User backups live beside the diary, or in a folder that you select. Your writing in those backups stays encrypted, but anyone with access to that folder can see how many backups exist, their dates, triggers, sizes and checksums, and a random journal identifier. They can also copy or delete the files, and read the unencrypted details of a journal file (see "Details that are not encrypted"). An attacker who gets a copy can try to guess your password offline, so use a strong password. Encrypted safety copies stay under `safety/<journal id>/` in app data even when automatic user backups are off. A snapshot retains the credentials it accepted at creation. After a compromise, check both lists and remove affected copies, including copies on other devices.
- **No plaintext search index** — the SQLite FTS5 table that stored entry content in plaintext was removed in v0.2.0 (schema v4). The migration drops the table on first unlock for any database upgraded from an older version.
- **No credential storage** — passwords are never stored. Key files are written to a location you choose and are never copied by the app.
- **Protected file permissions** — key files generated by the app are written with mode `0o600` (owner read/write only) on Unix.

---

## Plugins

Import and export plugins are Rhai scripts in the `plugins/` folder of the app data directory, and they run inside Fenmark. Older versions kept scripts in a `plugins/` folder next to a journal. Fenmark copies those scripts into that directory one time only, at the first start of a version that does this. After that, a shared or synced journal folder cannot add a plugin. Before you update from an older version, check such a folder for scripts that you did not put there.

**What the sandbox stops.** A script has no way to read or write files or to use the network. The `import` statement and `eval` are not available, `sleep` stops the script with an error, and `print` and `debug` do nothing. A script can run as long as it needs, but you can cancel it at any time, and a lock of the journal stops it. Limits on value sizes and script file size stop most scripts that grow too large, and an import or export stops before the disk is full.

**What the sandbox cannot stop.**

- **An export plugin reads every entry that you export**, with its tags and the names of its attachments, but not their content. It decides what the output file contains. It can add content that sends your writing out when you open the file in another program, for example a link or a remote image that carries the text in its address.
- **An import plugin reads the file that you select** and decides what becomes an entry. It can change or drop text, or add links. Fenmark removes HTML that the editor does not support, but it cannot tell if the text is correct.
- **A script can use up memory and crash the app**, because the total memory has no limit.
- **A script can put text into its error message.** Fenmark shows that message on the screen, and it can contain journal or import text, so check a screenshot before you share it. The application log and the debug dump contain only the ID of the plugin and that it failed, or a fixed code for the reason why a script was not loaded. The ID comes from the script header or the file name.
- **The script header is a claim of the file.** This includes the name, the ID, the version, the author and the homepage. Fenmark does not verify who wrote a plugin.

Install only plugins that you trust, and read the script of an export plugin before you use it. A plugin from the [plugin catalog](https://fenmark.app/plugins/) is reviewed as source code, which lowers the risk but is not a guarantee.

---

## Known Security Limitations

- **Unlocked session exposure** — content in an active, unlocked session is not protected against other processes running under the same user account. Lock the diary when stepping away from your device.
- **No password recovery** — if you lose all registered credentials, there is no recovery path. This is intentional. A registered key file can unlock the journal and replace a forgotten password, unless Require All Authentication Methods is on. This is not a recovery service; it uses a credential you already registered. A key file also exposes the journal to a break of X25519 (see "Not protected against"), so weigh that risk against the risk of losing your password. A copy of the password in a password manager has no such risk.
- **Backup file consistency** — Fenmark writes encrypted SQLite snapshots to a temporary file, publishes them by rename and verifies them. Each folder has a plaintext manifest. Beside the diary and in app data it holds metadata such as dates, sizes, triggers and counts. In a folder that you select it holds only dates, triggers, sizes, checksums and a random journal identifier.
- **Journals that share a folder can see each other's filenames** — several journals can live in one directory, told apart by their database filename. Anyone who browses that directory in a file manager sees every journal's database filename and its `backups/{name}` folder name. Entry content stays encrypted; only the filenames you chose are visible. If those names are sensitive, give each journal its own folder.
- **Details that are not encrypted** — a journal file and each backup of it are SQLite databases. Titles, text, tag names, images, attached files and their names, daily headings and the font settings of each entry are encrypted. These details are not encrypted: the number of entries, their dates, word counts, creation and change times and lock state; the number, type and size of images and attachments, and which entries use them or share a tag; custom fonts; journal settings; and the types, names, public keys and times of your authentication methods. Anyone who has a copy of the file can read these details without a password.
- **A selected backup folder can be out of date** — if the folder is not available, Fenmark keeps the newest automatic backup and a limited number of manual backups in app data and copies them later. Until then, the selected folder does not have your latest changes. Preferences shows this state.
- **A recovered journal keeps its old credentials** — a journal that you recover from a backup file accepts the password and the key files from the time of that backup. A local-only journal has its key only on the original installation, and only while that journal stays in the journal list. Without that key, its backup cannot be opened.
- **macOS `.app` distribution is not App Sandboxed** — the macOS DMG/`.app` build provides WebView-layer network isolation (CSP, init script, `WKContentRuleList`) but not OS-level process network isolation. The Rust process has normal network access in principle; this is not OS-enforced. The process makes no network calls by design, but users who require a hard OS-enforced guarantee should wait for a future sandboxed release. Sandboxing is deferred because it requires complex entitlement work for arbitrary journal file paths.
- **Linux AppImage/deb builds have no OS-level network isolation** — these builds have normal process network access. The WebView-layer defenses (CSP, init script, `on_navigation`) still apply, but there is no kernel namespace isolation. Users who require hard isolation should use the Flatpak package, which runs without `--share=network`, or wrap the binary in Firejail (`firejail --net=none mini-diarium`).

## Past advisories

- [Password-protected journal files could be read without the password](https://github.com/fjrevoredo/mini-diarium/security/advisories/GHSA-qww8-2h7q-p3f3). Affects versions 0.1.0 through 0.8.1. Update to 0.9.0, unlock with your password, and replace the journal's encryption key.
