# Backups

> Fenmark snapshots your journal before risky changes, restores the whole journal or specific entries in-app, and keeps tiered history going back a year.

Source: https://fenmark.app/docs/backups/

## What a Backup Is

A backup is a **snapshot**: a complete, ordinary Fenmark database file, encrypted exactly like your live journal with exactly the same key. There is no separate backup format. If you can open your journal, you can open its snapshots.

Snapshots are written with SQLite's `VACUUM INTO`, which rebuilds a clean copy rather than copying the file byte by byte. The copy is flushed to disk, moved into place atomically, and then reopened and checked before Fenmark reports it as created. A snapshot that exists is a snapshot that works.

## Automatic backups for this journal

Open **Preferences → Backups**. Under **Your backups**, turn off **Automatic backups on unlock, lock and exit** to stop automatic snapshots and cleanup for this journal. The switch starts on. It stays as you set it when you restore a backup.

If you have existing files, choose **Keep** or press Escape to leave them alone. The prompt counts any older safety copies in this folder. Deleting the listed backups also removes those older copies. **Back up now** still works with automatic backups off and leaves existing history alone.

On Windows, bulk deletion refuses links, junctions and other reparse points, including some cloud placeholders. If bulk deletion fails, check the remaining files in the backup folder before removing anything manually.

**Safety backups** always stay on. They protect the journal before risky operations. Both lists let you check, restore or delete individual snapshots after unlocking. A safety copy on this device cannot protect you against losing the device. Keep an independent backup as well, for example with a [backup folder on another drive](#choose-a-backup-folder).

## When Snapshots Are Created

The first four rows below produce safety copies. The last two produce user backups when enabled.

| Trigger | When |
|---|---|
| **Before a schema migration** | Whenever a new version of Fenmark needs to upgrade your journal's internal format. This is the important one. |
| **Before replacing the encryption key** | Every time you [replace the encryption key](https://fenmark.app/docs/preferences/#replace-the-encryption-key). |
| **Before a whole-journal restore** | A safety snapshot of your current state, taken before the journal is rolled back. |
| **Before a destructive action** | Resetting a journal, importing a file, removing an authentication method, or moving your journal to another folder. |
| **On unlock** | After you successfully unlock, if the journal changed since the last snapshot. |
| **On lock and on exit** | When you lock the journal or close the app, if it changed while it was open. |

Two rules keep this from filling your disk:

- **Nothing changed, nothing written.** Fenmark compares the database's internal change counter against the last snapshot. Opening your journal to read something produces no new snapshot at all.
- **At most one automatic snapshot per hour.** Explicit actions (a migration, a key replacement, a restore, a destructive action) ignore this and always snapshot.

What happens when a snapshot cannot be written depends on the action:

- **The action is refused** before a schema migration, an encryption-key replacement, and a whole-journal restore. Your journal is left untouched. Each of these rewrites or replaces the whole journal, so Fenmark does not start without a copy to go back to.
- **The action continues** when you reset a journal, import a file, remove an authentication method, or move your journal. Unlocking, locking, and closing the app continue too. Fenmark records the failure and shows it in **Preferences → Backups**. If Fenmark cannot write to the backup folder at all, this panel can miss the failure. **Back up now** always shows an error. Before you reset a journal, use **Back up now** if you want to be sure that a copy exists.

## Backup Location

By default, user backups are stored in a `backups/{journal name}/` subfolder inside the same directory as your `diary.db`, where `{journal name}` is your database filename without its extension (`diary` by default). Each journal gets its own folder. Default journal directories by operating system:

- **Windows**: `%APPDATA%\com.minidiarium\backups\diary\`
- **macOS**: `~/Library/Application Support/com.minidiarium/backups/diary/`
- **Linux**: `~/.local/share/com.minidiarium/backups/diary/`
- **Linux (Flatpak)**: `~/.var/app/io.github.fjrevoredo.mini-diarium/data/com.minidiarium/journals/backups/diary/`

If you have changed your journal location in Preferences, user backups are created in `{your chosen directory}/backups/{journal name}/` instead.

If several journals share one folder, each still gets its own `backups/{journal name}/` folder, but anyone who browses that folder can see every journal's database filename and backups folder name. Entry content stays encrypted. If those names are sensitive, give each journal its own folder.

When two database names share a stem, such as `work` and `work.db`, the first registered journal keeps the original folder. The other gets a separate folder such as `work.db.backups`. Existing mixed files stay in the original folder and appear under the first journal.

Safety backups stay in the application data directory even when you move the journal. Each registration has its own ID.

- Windows — `%APPDATA%\com.minidiarium\safety\<id>\`
- macOS — `~/Library/Application Support/com.minidiarium/safety/<id>/`
- Linux — `$XDG_DATA_HOME/com.minidiarium/safety/<id>/`, normally under `~/.local/share`
- Linux (Flatpak) — `~/.var/app/io.github.fjrevoredo.mini-diarium/data/com.minidiarium/safety/<id>/`

**Remove** in the journal picker leaves the database and user backups alone. Select the deletion checkbox only if you also want to remove the safety copies. Otherwise Fenmark keeps them separately and can clean them up after the newest copy is more than 12 months old. Adding the journal again starts a new safety list. If you selected a backup folder, the backups in that folder stay, but backups that still wait on this device are deleted with the journal. The dialog shows the folder of each group of backups and the number of waiting ones. Fenmark removes the journal only after you select **Delete these backups**. For a local-only journal, you must also select **Delete the key of this journal**, because without that key nothing can open its backups unless you added a password or a key file.

## Choose a Backup Folder

You can keep the user backups of a journal in a folder that you choose, for example on an external drive, a network drive or in a folder that your cloud software syncs. Each journal has its own setting.

1. Unlock the journal and open **Preferences → Backups**.
2. Under **Backup folder**, click **Change folder…** and select a folder.
3. If the journal already has backups, choose **Move** to take them with you, or **Leave them there**. Backups that you leave behind do not show in the list any more.

Fenmark makes a folder named `fenmark-<id>` inside the folder that you select, and writes only there. The ID is random. Other files in your folder are not changed. The cleanup rules below apply to this folder too. **Use the default folder** changes back to the folder next to the journal.

Fenmark reads and writes this folder through your operating system, as any other folder. It makes no network connection itself and does not ask for a server address or a network password. Connect the network drive in your operating system first.

Safety backups do not go to this folder. They stay on this device.

### When the folder is not available

A drive can be disconnected, and a network can be down. You can continue to write. Fenmark makes the backup on this device first and copies it to the folder later. The panel then shows **Waiting for the folder**, the number of backups that wait, and the time of the last copy.

- Fenmark tries again when the app starts, when you unlock or lock the journal, and at the next backup. Click **Try again** to start a copy yourself.
- While the folder is away, only the newest automatic backup and up to five manual backups wait on this device. This protects the free space of your disk.
- The list still shows the backups in the folder, but you need the folder to check, restore or delete them.
- Until the copy is done, the folder does not have your latest changes.

If Fenmark says that the folder does not hold the backups of this journal, check that the correct drive is connected. Fenmark does not make the `fenmark-<id>` folder again by itself, because an empty folder can mean that the wrong drive is connected. If you deleted the backups, select the folder again.

If Fenmark says that the list of backups is damaged when you select a folder, choose **Make a new list**. Fenmark reads the backup files again and does not delete them.

### What other people can see in the folder

Your titles, text, tag names, images, attached files and headings stay encrypted. A person who can open the folder can see how many backups exist, their dates, sizes, checksums and reasons, and the random journal ID. That person can also copy or delete the files. A copied backup file shows some details that are not encrypted, such as the number of entries and their dates. [SECURITY.md](https://github.com/fjrevoredo/mini-diarium/blob/master/SECURITY.md) has the full list.

A person with a copy can also try to guess your password. Use a strong password if other people can open the folder.

### Notes for your installation

- **Cloud-synced folders:** the sync software uploads the files, not Fenmark. A backup is safe in the cloud only after that software has finished. Keep the backup files available offline if your software has this option, because a restore needs the complete file.
- **Flatpak:** Fenmark refuses a folder outside its sandbox by default. See [Fenmark on Flatpak](#fenmark-on-flatpak).
- **Microsoft Store:** Windows can delete the app data when you uninstall the Store version. This includes a journal in the default location, its default backups and its safety backups. Select a backup folder outside the app data.

## Fenmark on Flatpak

By default, your journal, its backups and its safety backups all stay in the app folder `~/.var/app/io.github.fjrevoredo.mini-diarium/`. Automatic and manual backups work there without any setup.

**If you remove Fenmark together with its data, the journal and all these backups are deleted.** Keep a copy in another place:

1. If your journal has no password, first add a password or a key file in **Preferences → Security**, and keep the key file outside the app folder. Without this, nothing can open the copy after the app data is gone.
2. Open **Preferences → Backups** and click **Back up now**.
3. Click **Open backups folder**. If this shows an error, open the path from [Backup Location](#backup-location) in your file manager.
4. Copy the newest `backup-….db` file to another drive or folder.

The copy is encrypted. To use it, choose **Recover a journal from a backup file** in the journal picker.

Automatic backups to a folder outside the sandbox need permanent access. A folder that you only select is usually shared with Fenmark for a short time, so Fenmark refuses it. If you know Flatpak permissions, give access to the folder, for example with [Flatseal](https://flathub.org/apps/com.github.tchx84.Flatseal), and then select it as the backup folder.

## Backup Filenames

Each snapshot is named `backup-YYYY-MM-DD-HHhMMmSS.db`, for example `backup-2026-08-04-14h30m07.db`. The timestamp reflects local time at the moment the snapshot was taken.

Alongside them sits a `manifest.json` file recording when each snapshot was taken, why, how large it is, how many entries it holds, and which kinds of credential it accepts. It holds no entry text, no titles, no tag names, and no journal names. In a [folder that you choose](#choose-a-backup-folder), the manifest also leaves out the entry counts and the kinds of credential, and adds a checksum for each file and the random journal ID.

Keep the manifest. Fenmark can rediscover files without it, but their original reasons and check results may be lost.

## How Long Snapshots Are Kept

For **Safety backups**, Fenmark keeps the newest copy of each operation, the five newest overall and all copies younger than 30 days. Above 1 GiB or three times the journal size, whichever is larger, it removes the oldest eligible copies first, even within 30 days. It preserves the newest of each kind and copies in use, and warns if they exceed the budget.

Safety copies from older versions stay in **Your backups**. Automatic cleanup protects identified safety copies for 12 months from creation. A missing manifest can leave the reason unknown.

For **Your backups**, retention is **tiered**, so how much history you have does not depend on how often you open the app:

- the **10 most recent** snapshots, whatever their age
- **one per day** for the last 14 days
- **one per week** for the last 8 weeks
- **one per month** for the last 12 months

A snapshot that qualifies for more than one tier occupies one slot, not several. A burst of activity in a single afternoon cannot push out last month's copy.

![Diagram of the four retention tiers along a timeline, with any kept snapshot leading to Restore, and the Most Recent tier leading to Prune if the storage budget is exceeded](https://fenmark.app/assets/docs/diagrams/backups-rotation-lifecycle.svg "Snapshot retention tiers and what happens to a kept snapshot")

On top of that sits a storage budget of 2 GB, or three times the size of your journal, whichever is larger. If the snapshots exceed it, Fenmark thins the *most recent* tier first and protects the older ones, because those are the ones you cannot recreate.

Only files matching the `backup-*.db` naming pattern are managed. Anything else you put in the folder is left alone. Snapshots created by earlier versions of Fenmark are adopted automatically on first run, not discarded.

## Seeing Your Backups

Open **Preferences → Backups**. The panel lists every snapshot, newest first, with the date it was taken, why it was taken, how many entries it holds, its size, and the range of entry dates inside it.

Above the list is the state of the whole folder: whether backups are working, when the last one was taken, how much space they use against the storage budget, and the retention policy in words.

![Backups panel listing three manual snapshots with their entry counts, sizes, and Check, Restore, Delete, and Restore entries actions](https://fenmark.app/assets/docs/backups-01-panel-populated.webp "The Backups panel with a few snapshots")

Four things you can do from here:

- **Back up now** takes a snapshot immediately. Unlike the automatic ones, it ignores the once-per-hour limit and the "nothing changed" rule, so it always produces a snapshot.
- **Check** re-opens one snapshot and confirms your journal's key still decrypts every entry's title, text, tags, any attached images, and the daily headings inside it — not just a sample. Snapshots taken by an older version of Fenmark start as *Not checked*, which means "not confirmed yet", not "broken". A snapshot that fails the check is reported, never deleted: it may still open with the credential it was taken with. Snapshots taken before an encryption-key replacement fail the check for that reason.
- **Delete** removes one snapshot.
- **Open backups folder** opens this journal's own snapshot folder in your file manager. It never opens the shared `backups/` folder above it. If you chose a backup folder, it opens that one. Before the first snapshot exists, there is nothing to open yet.

### When the journal will not open

The same panel is reachable from the unlock screen, before you enter anything, via **View backups**. This is deliberate. The moment you most need to know which backups exist is the moment your journal will not open.

Everything you need to answer "is there a backup, and how recent is it?" still works there, because none of it needs your key: the dates, sizes, and reasons are readable from the snapshots and their manifest without decrypting anything. Entry counts and date ranges are held back until you unlock, so a passer-by at the lock screen learns that backups exist without learning how much you have written or over what span. The actions that do need the key (taking, checking, and deleting backups) are disabled until you unlock. If the journal uses a folder that you chose, this view says so but does not show where the folder is.

### When something is wrong

The panel replaces "Backups are working." with a plain-language cause when it can find one:

- **The last attempt failed.** Backups taken as the app locks or exits run in the background, so a failure has nowhere to appear at the time. It is recorded and shown here instead. Open the backups folder and check it is reachable and has free space.
- **The folder cannot be used.** Usually a journal on a removable or synced drive that is disconnected, so reconnect it. It also covers the case where the backups folder still has an address but nothing usable at it: something else, a file for instance, has taken its place, or the folder itself can no longer be read. That second case is worth stating separately because no failure record can be written into a folder that cannot be written to, so this line is the only warning you get.
- **Fenmark waits for the backup folder that you chose.** The drive can be disconnected, full or read-only. The line says which. See [When the folder is not available](#when-the-folder-is-not-available).
- **Backups are over their storage limit.** Not an error. Fenmark trims the most recent snapshots first and keeps the older ones.

## Restoring

Restoring is now built into the app, in two forms, both reachable from **Preferences → Backups**.

**Whole-journal restore** rolls your entire journal back to the moment a snapshot was taken. Click **Restore** on a backup: Fenmark names the date, warns that entries written since then will be replaced, and takes a safety snapshot of your *current* state before touching anything — so restoring is reversible even if you picked the wrong one. No password or key file is asked for: a password change only re-wraps your existing key, so whatever unlocked the journal a moment ago also opens every snapshot it produced since the last [encryption-key replacement](https://fenmark.app/docs/preferences/#replace-the-encryption-key).

After a whole-journal restore, Fenmark reloads the editor before you can type again. Edits queued against the old journal cannot overwrite restored entries.

A whole-journal restore also brings back the [daily headings](https://fenmark.app/docs/writing-entries/#daily-headings) of the snapshot. A per-entry restore does not change the list.

Fenmark refuses a whole-journal restore of two kinds of snapshot, and says so before it changes anything:

- A snapshot taken **before the last encryption-key replacement**. It uses the old key, so bringing it back would bring the old key back too.
- A snapshot taken by an older version of Fenmark whose password uses an older format. Fenmark updates the password format of the live journal the next time you unlock it with the password; older snapshots keep the old format.

You can still use **Restore entries…** on both kinds, with a credential that the snapshot accepts.

**Per-entry restore** recovers specific entries without touching the rest of your journal. Click **Restore entries…** on a backup to browse what it contains. The dialog names the snapshot's date and entry count before listing anything, so you know exactly which backup you are looking at. Each entry is flagged if it is missing from your current journal, shorter there than in the backup, or already present, so it is clear what is worth recovering. Restoring an entry never overwrites anything — it is added alongside whatever your journal already holds for that date — and the result states how many entries were added. Tags, images, and attached files on a recovered entry come back with it. If the backup does not contain an image that the entry refers to, that image is left out and the rest of the entry is restored. Each entry is restored completely or not at all: if part of an entry cannot be restored (for example, one of its attached files is damaged in the backup), that entry is not added, and nothing from it is left in your journal. The restore stops at that entry. The entries restored before it stay, and they are removed from the selection. The entry that failed and the entries after it stay selected, and the dialog tells you that the restore stopped. If you click **Restore selected** again, only the entries that were not added are restored. An entry that you select again after it was restored is added a second time, because restoring never replaces an entry. This is the one that matters when you only lost a day or two, not the whole journal.

![Restore individual entries dialog listing ten entries from a snapshot, each marked "Already in your journal"](https://fenmark.app/assets/docs/backups-02-inspect-dialog.webp "Browsing a snapshot's entries before restoring")

Nothing decrypted is ever written to disk during either kind of restore.

**Do not point Fenmark at a snapshot where it sits.** A snapshot is a working database, so **+ Open Existing** would happily open one — and opening it as a journal writes to it, destroying the untouched restore point. The app refuses `backup-*.db` files and anything inside a `backups` folder for exactly that reason. Both restore paths above read snapshots safely; you never need to do this by hand.

### Recover a Journal From a Backup File

Use this when the journal itself is gone: on a new computer, after a disk failure, or when the journal is no longer in your list.

1. If the backup is on a network drive or an external drive, connect it. You can also copy the file to the computer first.
2. In the journal list, click **Recover a journal from a backup file…**. If you see the unlock screen, click **← Back to Journals** first.
3. Select a `backup-….db` file. In a backup folder that you chose, the files are inside `fenmark-<id>`. Fenmark shows the date of the backup and how to open it.
4. Enter a name, choose where to save the journal, and click **Recover journal**.
5. Unlock the new journal with the password or key file that it had **on the date of the backup**.

Fenmark makes a new journal from a copy. The backup file does not change, and an existing file is never replaced. The new journal starts with the default backup folder, so select your backup folder again if you want one.

**A backup of a local-only journal needs the original installation.** Such a journal has no password. Its key is only in the settings of the Fenmark installation that made it, and only while the journal is in the journal list. On another computer, or after a reinstall that deleted the app data, nobody can open this backup. Add a password or a key file to the journal now, then make a new backup.

## Custom Journal Locations

When you move your journal to a different folder via Preferences, `diary.db` is physically moved to the new location and future user backups go into `{new location}/backups/{journal name}/`. If you have existing user backups, Fenmark asks whether to move them too. Safety copies stay in app data. If you [chose a backup folder](#choose-a-backup-folder), the backups stay in that folder and Fenmark does not ask.

**If you decline, existing snapshots stay in the old folder.** Fenmark tells you where before the move finishes. If you want to keep that history later, copy the old `backups/` folder to the new journal directory by hand.

## Cloud-Synced Locations

If you place your journal directory inside a cloud-synced folder (Dropbox, OneDrive, iCloud Drive, and so on), both `diary.db` and the `backups/` subfolder are included in the sync, giving you off-site backup on top of local snapshots.

To sync only the backups, leave the journal where it is and [choose a backup folder](#choose-a-backup-folder) inside the synced folder. This is the safer choice, because the sync software never touches the open journal.

Keep in mind that Fenmark does not coordinate concurrent access. **Do not open the same journal from two devices at the same time.** The encrypted database file is not designed for simultaneous multi-device write access.

## Snapshots Are Encrypted, and What That Costs You

Snapshots are fully encrypted with the same key as your live journal. A snapshot without your credentials is unreadable. That is the point, and it has three consequences worth knowing before you need them.

**A snapshot keeps the credentials it was taken with.** A snapshot preserves its authentication slots, so it accepts the credentials that were registered when it was taken. A new password, also one set with a [registered key file](https://fenmark.app/docs/preferences/#replace-a-forgotten-password-with-a-key-file), applies to the live journal and to snapshots taken after the change. Snapshots taken before the change still open with the **old** password, or with a key file that was registered at that time. Keep the old password somewhere safe, or take a fresh snapshot right after changing it.

Three cases are different:

- **Opening a snapshot on its own** (for example, **Restore entries…** while the journal is locked) asks for a credential that the snapshot accepts.
- **Restoring while unlocked** asks for no credential. The master key is the same, so the open session can read every snapshot of this journal taken since the last encryption-key replacement. A snapshot from before it needs a credential that the snapshot accepts.
- **Unlocking after a whole-journal restore** uses the snapshot's credentials and its **Require All Authentication Methods** setting, because the restore brings them back. If you restore a snapshot from before a password change, the old password is the password again. If you restore a snapshot from before you registered a key file, that key file does not unlock the journal at the next lock. Make sure you know a credential that the snapshot accepts before you restore it.

**Removing an authentication method does not revoke it retroactively.** A key file you removed still unlocks every snapshot taken while it was registered. If you removed it because it was compromised, delete the snapshots that predate the removal too.

**Local-only journals need this device.** A journal with no password is protected by a device-bound key stored in Fenmark's `config.json`, which lives in the app data directory and is **not** part of the backups folder. Copying the backups folder to another machine is not enough to restore it there. If that matters to you, add a password or a key file to the journal and take a new backup. Only backups taken after that are portable.
