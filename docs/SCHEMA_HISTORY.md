# Schema History

What each journal schema version changed, and why. The rules that are active now are in
[src-tauri/CLAUDE.md](../src-tauri/CLAUDE.md) (Gotcha #1). The code is in
`crates/mini-diarium-core/src/db/schema/`. For each schema bump, add an entry here.

## v4

`entries_fts` was removed in v4 for security (it stored plaintext).

## v5

v5 added `id INTEGER PRIMARY KEY AUTOINCREMENT` for multi-entry-per-date support.

## v6

v6 added the `db_settings` table (`require_all_auth` flag + HKDF-SHA256 MAC) to bind multi-auth requirement to the encrypted database rather than `config.json`.

## v7

v7 added `tags` (AES-256-GCM encrypted name, HKDF-SHA256 keyed fingerprint for dedup) and `entry_tags` (association table with `ON DELETE CASCADE` on both sides).

## v8

v8 added `custom_fonts` (unencrypted BLOB storage for user-uploaded font files; `UNIQUE(family, weight)` constraint; Regular weight required before Bold).

## v9

v9 added `entry_metadata_encrypted` (nullable BLOB on the `entries` table, encrypted with the journal master key, context "entry_metadata") to store per-entry metadata such as font family and font size.

## v10

v10 added `images` (content-addressed encrypted image store; HKDF-SHA256 fingerprint for dedup; AES-256-GCM encrypted `data` BLOB) and `entry_images` (junction table with `ON DELETE CASCADE` on `entry_id`, `ON DELETE RESTRICT` on `image_id`).

## v11

v11 added `thumbnail_data`, `thumbnail_mime_type`, `width`, `height`, `byte_size`, `thumbnail_version` columns to `images` (nullable; backfilled lazily).

## v12

v12 added `preview_enc BLOB` (nullable; AES-256-GCM encrypted 200-char plaintext preview; context `"entry_preview"`; populated by `insert_entry`/`update_entry` on every save; NULL for entries not yet saved since v12 upgrade; `get_entries_for_timeline` falls back to full-text decryption when NULL).

## v13

v13 added `locked INTEGER NOT NULL DEFAULT 0` (plaintext, non-sensitive per-entry "lock against accidental edits" flag, TODO-0071; **not** a security boundary — never routed through the content-save path). It is toggled by the dedicated `set_entry_locked` command (targeted UPDATE, no re-encryption); `get_locked_entry_dates` feeds the calendar indicator. **Core owns the lock rule**, not the commands: `update_entry_with_images`, `delete_entry_by_id`, `add_tag_to_entry`, `remove_tag_from_entry`, `add_attachment_to_entry`, and `remove_attachment_from_entry` check it inside their write unit and return `db::ERR_ENTRY_LOCKED` (exactly `"entry is locked"`). Commands must pass that error through unwrapped (`mapTauriError` matches it exactly) and must not add their own pre-check; `delete_entry_if_empty` maps it to `Ok(false)` because its auto-lock and app-close callers cannot show an error. The raw primitives `insert_entry` / `update_entry` skip the lock and the image links, so the façade exports them only with `test-support` (fixtures and benches); production code uses the `*_with_images` writes. See `crates/mini-diarium-core/API.md` ("Entry lock"). `recalculate_all_word_counts` (TODO-0111, manual bulk word-count rescan) takes the opposite stance on a locked row: it *skips* it (counted in `skipped_locked`) rather than rejecting the whole command, since the operation's purpose is to fix as many entries as it safely can in one pass.

## v14

v14 added `attachments` (content-addressed encrypted file store, TODO-0114: HKDF-SHA256 fingerprint for dedup via `image_fingerprint` — safe to reuse because it is a separate table; AES-256-GCM encrypted `data`; plaintext `mime_type` + `byte_size`) and `entry_attachments` (link table; the per-entry file **name** is encrypted on the link row; `ON DELETE RESTRICT` on both `entry_id` and `attachment_id` — TODO-0123: `entry_id` must not cascade, so an older app that treats an attachment-only entry as empty fails to delete it instead of dropping its links; `delete_entry_by_id` removes the links explicitly before the entry). Ownership is explicit: the links change only through `add_entry_attachment`/`remove_entry_attachment`, per-entry backup restore (crate-private `link_attachment`), and `delete_entry_by_id` — the entry save path never scans HTML for attachments. Per-entry restore is atomic per entry: blobs, row, links, and tags of one entry commit together or not at all. Orphan blobs are removed by `cleanup_orphaned_attachments` on remove and in `delete_entry_by_id`. An entry with attachments is never "empty": `delete_entry_if_empty` refuses it and `entry_has_content` reports true.

## v15

v15 deletes the v1/v2 `metadata` password rows (`password_hash`, `salt`) and the `min_reader_version` marker, so older apps refuse a v15 journal; every connection also sets `PRAGMA secure_delete = ON`. Password slots move to password-slot format v2 lazily on the next password unlock (`auth/upgrade.rs`, called from `perform_unlock` after every policy check). `db_settings.master_key_generation` counts master-key rotations (`auth/rotate.rs`); whole-journal restore refuses a snapshot with a lower generation or with an original-layout password slot.

## v16

v16 added `entry_templates` (AES-256-GCM encrypted `body_encrypted`, nullable `name_encrypted`; one `heading_list` row holds the daily headings as versioned JSON) and deletes the `min_reader_version` marker again, because a v15 app could rotate the master key without re-encrypting the table.
