# User-selected backup folder and journal recovery

Accepted for TODO-0174. The user can select any folder that the operating system offers, for example a second drive or a mounted share. Such a folder can be slow, missing, shared, or replaced by a different disk. None of these conditions may stop the journal, and none may lose a good backup.

## Store ownership

Fenmark writes only in `<selected folder>/fenmark-<journal id>/`. The ID is random and says nothing about the journal. The manifest in this folder repeats the ID, so the app can recognize its own store. After setup, the app never creates a missing store again: an unmounted drive can leave an empty folder on the system disk, and new backups there would look correct. A missing store is "not available" until it returns or the user selects a folder again.

The app deletes only its own files by name, never the folder. It refuses a store or file that is a symlink or a junction. It accepts cloud placeholders, because synced folders use them.

## Local catalog and outbox

`<app data>/user-backups/<journal id>/` holds a catalog and an outbox. A trigger writes and verifies the snapshot in the outbox while it holds the usual journal locks. A worker then copies the bytes without a journal lock, reads them back, compares the hash and renames the file. The list, health and deduplication use the catalog, so they work while the folder is offline.

SQLite never opens a file in the external store, because its locks are not reliable on SMB and FUSE. Restore, inspection and verification first copy the file to app data.

The outbox keeps the newest automatic snapshot and a small number of manual snapshots. A full system disk would also stop the safety backups.

An operation that the user stopped waiting for must not commit. Each one checks its cancel flag and the session again under the commit lock.

## What the folder shows

The external manifest holds dates, triggers, sizes, SHA-256 checksums and the journal ID. It has no counts, date ranges or sign-in types. This limits the manifest only: a journal file has plaintext details of its own, listed in [SECURITY.md](../../SECURITY.md).

## Recovery

A backup file becomes a journal again through a copy: check, stage, publish under a new name without overwrite, register. The normal unlock screen then opens it, so all sign-in rules apply without a second implementation. A local device key goes to the new registration only when the backup has no other sign-in method.

## Consequences

- Removal of a journal from the list keeps the external store. The waiting backups exist only on this device and go away with the registration, so the user must confirm their number. The backend refuses the removal when more of them wait, or when it cannot count them. The cleanup at app start never deletes a waiting backup, also when its journal is not in the list any more.
- Where the app mentions backups in the backups panel or in the Remove dialog, it shows their folder, because a number alone does not help the user to find them. The lock screen shows no path, only the button that opens the folder.
- An older app version does not know the setting. It uses the default folder and removes the setting when it saves `config.json`.
- Flatpak document-portal paths are refused as a store, because the grant can end. They are accepted as the source of a recovery, which reads the file once.

See [the safety backup decision](2026-12-safety-backup-store.md) for the copies that stay in app data.
