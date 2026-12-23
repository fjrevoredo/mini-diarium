# Separate safety copies from user backups

Accepted for TODO-0173. A journal can be on a removable device and the user may manage its history elsewhere. Neither condition should prevent Fenmark from protecting a risky write.

Use separate manifests and retention in the user folder and in app data under `safety/<journal key>`. The key comes from the registration ID. Copies of the same database have independent registrations, whereas an embedded UUID would couple their histories. Unregistered sessions use a reserved directory. IPC resolves each filename against the current registration and store. A folder that the user selects changes only the user store; see [User backup folder](2026-12-user-backup-folder.md).

A shared folder would make safety depend on user retention and on a writable journal volume. Keep the newest safety copy per operation and protect open files. The five newest and last 30 days also survive unless the larger of 1 GiB and three journal sizes requires pruning. Protect identified legacy safety files from user retention for twelve months from creation. See [the user guide](../../website/docs-src/09-backups.md) for removal and failure behavior.
