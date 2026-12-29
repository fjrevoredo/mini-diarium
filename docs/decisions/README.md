# Architecture Decision Records

One file for each decision that a future developer might reopen. Name: `YYYY-MM-topic.md`. Add each new record to this list, in one sentence.

- [Passwordless journals](2026-04-passwordless-journal.md): why local-only journals keep a device-bound key in `config.json` and not in the OS keychain, the threat model, and the migration path.
- [Settings storage taxonomy](2026-05-settings-storage-taxonomy.md): where each type of setting belongs (`localStorage`, `config.json`, `db_settings` or memory), with a flowchart and an inventory.
- [Feature flags](2026-06-feature-flags.md): build-time gates (`experimental` Cargo feature and `VITE_EXPERIMENTAL`) and the runtime opt-in tier.
- [Core crate distribution](2026-07-core-crate-distribution.md): the library crates ship as a tagged git dependency, and crates.io is deferred.
- [Schema forward compatibility](2026-09-schema-forward-compatibility.md): every open path refuses a journal or backup with a newer schema, unless `min_reader_version` permits it, and when a migration may write that marker.
- [Safety and user backups](2026-12-safety-backup-store.md): store identity, retention and failure boundaries.
- [User backup folder](2026-12-user-backup-folder.md): external store ownership, catalog and outbox, offline rules, reduced manifest, and journal recovery.
- [Imports and exports of any size](2026-12-imports-exports-any-size.md): one job at a time, cancel before lock, two-thread import, temporary export file, and all limits.
- [Plugin catalog](2026-12-plugin-catalog.md): curated catalog on the website, no connection from the app, separate repository, and review of every version.
- [Release pipeline redesign](2026-12-release-pipeline-redesign.md): 100% GitHub-hosted split macOS universal build with native `tauri bundle`, Thin LTO, one-step `release-promote.yml`, Nix `importNpmLock`, release-commit CI trim, and Partner Center REST API guard (supersedes DEC-016 and DEC-024).
