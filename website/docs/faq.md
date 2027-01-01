# FAQ

> Answers to common questions about Fenmark: password recovery, encryption model, cross-device sync, key files, authentication slots, and mobile support.

Source: https://fenmark.app/docs/faq/

## I forgot my password. Can I recover my entries?

Only if you registered a key file as an authentication method. With a registered key file, unlock the journal on the "Key File" tab of the unlock screen. You can then set a new password in **Preferences → Security → Change Password** by selecting **Registered key file** as the proof ([steps](https://fenmark.app/docs/preferences/#replace-a-forgotten-password-with-a-key-file)). This option is not available while **Require All Authentication Methods** is on. If you have neither your password nor a registered key file, your entries cannot be recovered. This is by design: your entries are encrypted with a random master key, and each password or key file only unlocks a wrapped copy of it. Fenmark keeps no other copy of that key and no recovery service.

## Where is my data stored?

Locally on your machine in an SQLite database. See the [Backups](https://fenmark.app/docs/backups/) section for the exact default path on your operating system. You can also [choose a folder for the backups](https://fenmark.app/docs/backups/#choose-a-backup-folder), for example on an external or network drive.

## I have a new computer, or my journal file is gone. How do I use a backup?

In the journal list, click **Recover a journal from a backup file…** and select the backup. Unlock the new journal with the password or key file that it had on the date of the backup. See [Recover a journal from a backup file](https://fenmark.app/docs/backups/#recover-a-journal-from-a-backup-file). A backup of a local-only journal, which has no password, opens only with the Fenmark installation that made it.

## My journal file is not found or not reachable. What can I do?

When Fenmark cannot find the file of a journal in your list, it does not ask you to create a new journal. The screen shows the path where it looks.

- **Journal location not reachable:** Fenmark cannot read the folder. Usually the drive is not connected, a network drive is offline, or the folder was moved, renamed or protected. Your journal is not necessarily lost.
- **Journal file not found:** the folder is there, but the journal file is not in it.

What to do:

1. If the journal is on an external or network drive, connect the drive. Click **← Back to Journals** and open the journal again.
2. If you moved or renamed the file or its folder, click **Remove from list**. This does not delete the journal file. Then use **+ Open Existing** to select the file in its new place.
3. If the file is gone, [recover the journal from a backup file](https://fenmark.app/docs/backups/#recover-a-journal-from-a-backup-file).

**Do not remove a [local-only journal](https://fenmark.app/docs/getting-started/#local-only-journals-no-password) from the list.** Its key is saved with the list entry, and without the key nothing can open the file or its backups. Put the file back at the path on the screen.

**Create a new journal here** makes an empty journal at the same path. It does not bring back the missing file. Fenmark does not offer it for a local-only journal, because the new journal would replace the key.

## Does Fenmark connect to the internet?

Never. Fenmark makes no network requests, collects no analytics, sends no telemetry, and does not check for updates automatically. All data stays on your device, unless you select a journal or backup folder on a network drive or in a synced folder. Then your operating system or your sync software moves the encrypted files.

Release notes for each version are bundled with the app itself and displayed in the **notification center** (bell icon in the header). No network call is made. The notes ship as a local file inside the application bundle.

## Can I sync across devices?

Not directly. Fenmark is local-only by design. You could manually copy the `diary.db` file to another device, but simultaneous access from multiple devices is not supported and could corrupt the database. If you want cloud backup, place your journal directory inside a synced folder (Dropbox, OneDrive, iCloud Drive) and only open it from one device at a time.

## Why does it say my journal or backup "requires a newer version of the app"?

A newer version of Fenmark changed the journal format, and this copy of the app is older. This usually happens when two computers share a journal through a synced folder and one of them has not been updated yet. Fenmark refuses to open the journal, and does not change the file, so that the older app cannot damage data it does not understand. Update the app on this computer to open the journal again. The same message on a backup means the backup was made by a newer version; update the app to inspect or restore it.

This protection starts with version 0.7.4. Versions before 0.7.4 cannot detect a newer journal, so update every computer that shares the journal.

## I used Mini Diary before. Can I migrate?

Yes. Export your journal from Mini Diary as JSON, then import it in Fenmark with **Import...** in the `⋮` menu, using the Mini Diary JSON format. All entries are imported with their original dates.

## How does the encryption work?

Fenmark encrypts each journal entry using AES-256-GCM with a random master key. The master key is never stored in plaintext. It is wrapped (encrypted) by a key derived from your password using Argon2id and HKDF-SHA256, and only the wrapped version is saved to disk. When you unlock, your password re-derives the wrapping key, which decrypts the master key in memory. Fenmark never writes the unprotected master key to its files, and it overwrites the key in memory when you lock. If a backup starts at lock, the key stays in memory until that backup ends. Your operating system can still write memory to a swap file, a hibernation file, or a crash dump, so use full-disk encryption to protect those files.

## Should I replace the encryption key?

Replace it when an older copy of your journal file may be in the wrong hands: a lost or sold computer, an old cloud folder, a shared drive, or a backup you gave away. **Preferences → Security → Replace Encryption Key** encrypts every entry again with a new random key. Your password and key files stay the same. Copies taken before the replacement still use the old key, so delete the ones you do not need. See [Preferences](https://fenmark.app/docs/preferences/#replace-the-encryption-key).

Changing your password does not do this. A password change only re-wraps the same key, which is why it is fast.

## Can I use multiple passwords or unlock methods?

Yes. Fenmark supports multiple authentication slots. You can register a password and one or more key files. Each method independently wraps the same master key. You can add or remove methods in **Preferences → Authentication Methods** without re-encrypting your entries. At least one method must remain active.

You can also enable **Require All Authentication Methods** in **Preferences → Security**. When active, every registered method must be provided at unlock, for example both your password and your key file. Somebody who has only one of them cannot open the journal in Fenmark. The app makes this check, and the encryption does not: each method can decrypt the journal on its own, so the setting does not protect a copied journal file.

## What is a key file?

A key file is a private key stored as a file on disk (or a USB drive, or a password manager). It plays the same role as a password but is a file you present instead of something you type. Key files use X25519 ECDH internally. Generate one from **Preferences → Authentication Methods → Add Key File**, then keep the `.key` file somewhere safe.

We do not recommend new key files at this time, because X25519 is at risk. See the next question.

## Are key files still safe to use?

They carry a risk that passwords do not. In December 2026, US agencies asked for a fast move away from a group of elliptic curves that includes the one that key files use. They have not published an attack. If somebody can break that algorithm, they need only a copy of your journal to read it, even if it also has a strong password. Journals that never had a key file are not affected. If you removed a key file earlier, older copies of the journal still carry the risk.

To remove the risk, follow [Stop using a key file](https://fenmark.app/docs/preferences/#stop-using-a-key-file). We plan a new type of key file without this algorithm.

## What happens if I delete or lose my key file?

If you have another authentication method (a password, or another key file) still registered, you can still unlock your journal. If the key file was your only method, the journal is permanently inaccessible. If you rely on key files, always register a password too.

## Is there a mobile app?

Not currently. Fenmark is a desktop app for Windows, macOS, and Linux. A mobile version is in our long-term vision if there is enough demand, but it is a significant development and maintenance effort. We are currently focused on keeping the desktop experience at the highest quality standards.

## Where can I report a security issue?

See the [Security Policy](https://github.com/fjrevoredo/mini-diarium/blob/master/SECURITY.md) in the repository. Do not open a public GitHub issue for security vulnerabilities.
