---
title: Exporting Data
slug: export
description: Export your journal as JSON, Markdown, or PDF. JSON preserves IDs, tags, and metadata; Markdown is human-readable; PDF creates a formatted A4 document.
order: 6
updated: 2026-12-28
tags: export, backup, JSON, Markdown, PDF, print, portability, tags
---

## Opening the Export Dialog

Click the **⋮** menu in the header and select **Export...**.

![Export Entries dialog with two specific dates and one tag selected](/assets/docs/export-01-dialog-v2.webp "The Export Entries dialog")

## Choose What to Export

By default, an export contains all entries. You can limit it by date, by tag, or by both. The filters work the same for JSON, Markdown, PDF, and plugin exports.

Under **Filter**, select the dates:

- **All entries**
- **Date range**: from a first day to a last day, both included
- **Single month**
- **Specific dates**: one or more single days, which do not need to be next to each other. Select a date and click **Add date** for each day. A date that is still in the field is exported too. If you already added other dates, the dialog reminds you of this.

The export button stays off until the dates are complete and valid.

Under **Tags**, select one or more tags. The list appears when your journal has tags. If you select none, tags do not limit the export.

- With several tags, an entry is exported when it has **at least one** of them.
- With tags and dates, an entry must match **both**. For example, the tags `travel` and `work` with the month March export all entries from March that have the tag `travel`, `work`, or both.

If no entry matches, Fenmark tells you so and saves no file. An older file with the same name does not change.

An exported entry always lists all its tags, not only the selected ones.

## Built-In Export Formats

Exports to JSON and Markdown, and with plugins, work with a journal of any size. See [Progress, Cancel and Lock](#progress-cancel-and-lock).

### JSON Export

The JSON format is the primary structural export. It outputs a `metadata` block and an array of entries under the `"entries"` key:

```json
{
  "metadata": {
    "application": "Fenmark",
    "version": "0.5.0",
    "exportedAt": "2024-01-15T12:00:00Z"
  },
  "entries": [
    {
      "id": 1,
      "date": "2024-01-15",
      "title": "My Entry",
      "text": "<p>Entry content as HTML...</p>",
      "dateUpdated": "2024-01-15T10:05:00Z",
      "tags": ["travel", "work"],
      "metadata": {
        "fontFamily": "Noto Serif",
        "fontSize": 16.0
      }
    }
  ]
}
```

Every entry includes a `"tags"` array (empty `[]` if the entry has no tags; tags are listed in alphabetical order) and an `"attachments"` array of `{ "name", "mime_type", "byte_size" }` objects (empty `[]` when there are none). The JSON file lists attachments by name only; it does not contain the file contents. Entries with font metadata include a `"metadata"` object containing `fontFamily` and `fontSize`; entries without entry-level font defaults have no `metadata` field.

This format preserves entry IDs, timestamps, tags, and font metadata. It can be re-imported into Fenmark, and the entries keep their tags. The JSON importer automatically handles both the old Mini Diary date-keyed format and the new array format with optional metadata for backward compatibility. If the JSON contains embedded `data:image/...` content, Fenmark normalizes those images into its encrypted image store during import while preserving the visible content of the entry. Inline attachment references are removed on import, because the attachment files are not part of the JSON file. Stored image references (`image-id://` links, which a normal export never writes) are removed the same way, because they name images in a different journal.

### Markdown Export

The Markdown export produces a human-readable text file, grouped by date. If a day has multiple entries, each appears under its own sub-heading.

If an entry has tags, a `*Tags: …*` line is written immediately after the title (or date heading when there is no title) and before the entry body:

```markdown
## 2024-01-15
**My Entry**
*Tags: travel, work*

Entry content here...
```

Entries with no tags have no tags line. Tags appear in alphabetical order.

Attachments are written as decrypted files into an `assets/` folder next to the Markdown file (named `attachment-<n>-<file name>`), and each entry with attachments ends with an `*Attachments:*` list that links to them. Inline attachment references in the text become links to the same files. **The `assets/` folder contains your attachments unencrypted**, like the export itself.

**Flatpak:** if your entries contain pictures or attachments, this export shows **Export Failed** and saves no file. Flatpak lets Fenmark write the file that you select, but not a new `assets/` folder next to it. Use **Markdown (inline images)**, which puts the pictures into the file and lists attachments only by name. With permanent access to the folder, for example through [Flatseal](https://flathub.org/apps/com.github.tchx84.Flatseal), the normal Markdown export works too.

Markdown is a best-effort, text-focused conversion of the stored HTML editor content. Bold, italic, strikethrough, inline code, and links convert to native Markdown syntax. Underline, highlighted/background color, text color, and font family/size have no standard Markdown equivalent, so the formatting is dropped while the text itself is always kept. Complex formatting (tables, images) may not convert perfectly, but the text is always readable. **For full-fidelity export including font metadata, use JSON instead.**

### Print / PDF

The **Print / PDF** option opens a save dialog and creates a formatted A4 PDF directly at the path you choose.

The print output uses a clean, readable layout with:
- A "Fenmark" header and the generation date
- Entries grouped by date, with each date on its own page
- Entry titles, tags (when present), and the full entry content
- The names of an entry's attachments (the files themselves are not printed); inline references show as 📎 and the file name
- Standard formatting for headings, lists, blockquotes, and code blocks

The [filters](#choose-what-to-export) work the same as for file exports. Select them before clicking **Print**.

If you cancel the save dialog, no file is written. PDF generation happens locally and no data leaves the app.

## Progress, Cancel and Lock

This applies to JSON, Markdown, PDF, and plugin exports.

- File exports show how many entries are done, while PDF export shows a busy indicator while pages render. Clicking **Cancel** stops the export (PDF export stops at the next image/page/write boundary and never publishes the file).
- Pending edits are flushed before export starts.
- An older file with the same name is replaced only when the export is complete. After **Cancel**, an error or a full disk, it is unchanged.
- **If the journal locks or switches during the export, any temporary print layer is removed immediately and no file is saved.** This includes the automatic lock.
- If the journal changes during a file export, the export stops so a file never mixes two states of your journal.
- Fenmark does not replace files that belong to a journal, for example `diary.db`, `config.json`, or a backup — including links or aliases pointing to them.

A Markdown export can write many files into `assets/`. Fenmark prepares all of them first and moves them at the end. If this last step fails, some files in `assets/` can already be new, and the message tells you how many. Fenmark never deletes other files in `assets/`.

After a crash or a power failure, a file or folder named `fenmark-incomplete-export-….tmp` can stay next to the export file. **It contains readable text from your journal.** You can delete it.

## Why Export?

- **Backup**: Export a copy of your entries for safekeeping before changing devices or reinstalling.
- **Migration**: Move your writing to another app or format.
- **Archiving**: Create a readable offline archive of your journal.
- **Processing**: Use JSON for programmatic processing of your entries.

Note that exported files are not encrypted. Store them securely if they contain sensitive content.

An export contains your entries. It does not contain the list of [daily headings](/docs/writing-entries/#daily-headings) from Preferences. Headings that you inserted into an entry are part of that entry, so they are exported. A [backup](/docs/backups/) contains the list.

## Custom Export Formats via Plugins

If you need a specific export format not covered by the built-in options, you can write a custom Rhai export plugin and install it in **Preferences → Plugins**. See the [Plugins](/docs/plugins/) section for details. A plugin can list the tags and the names, types and sizes of the attachments of an entry. It never gets the content of an attachment.
