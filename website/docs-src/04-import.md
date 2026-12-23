---
title: Importing Data
slug: import
description: Import journal entries from Mini Diary, Day One, jrnl, or plain text files. Fenmark includes built-in importers and supports custom Rhai import plugins.
order: 5
updated: 2026-12-23
tags: import, migration, Mini Diary, Day One, jrnl
---

## Opening the Import Dialog

Click the **⋮** menu in the header and select **Import...**.

![Import Entries dialog with a format dropdown and a file picker](/assets/docs/import-01-dialog.webp "The Import Entries dialog")

## Built-In Import Formats

Fenmark can import entries from several popular journaling apps:

| Format | Source App | How to Export |
|--------|-----------|---------------|
| Mini Diary JSON | Mini Diary | Use the built-in export feature in Mini Diary |
| Day One JSON | Day One | Use "Export → JSON" in Day One |
| Day One TXT | Day One | Use the plain-text export option in Day One |
| jrnl JSON | jrnl | Run `jrnl --export json > export.json` |

## How Imports Work

Imports are **additive**. If an imported entry falls on a date that already has entries in Fenmark, the imported content is added as an additional entry for that date rather than merging or replacing existing content.

This means you can safely import without worrying about overwriting your existing writing.

Images embedded in the import file as `data:` images are stored in your journal's encrypted image store. Two kinds of reference are removed on import, because they name files in a different journal: inline attachment references and stored image references (`image-id://` links). The rest of the entry is imported.

The tags of entries are imported from Mini Diary JSON files, which include the JSON exports of Fenmark, from Day One JSON and from jrnl JSON. Fenmark creates the tags that your journal does not have. If a tag with the same name exists, the entry gets that tag; upper and lower case make no difference. For jrnl, the `@` or `#` before the name is left out. A Day One TXT file has no tags.

Fenmark keeps the formatting that its editor supports and removes all other HTML, such as scripts, style sheets and images that point to the internet. This applies to every import format, to plugins and to Markdown files.

Every entry needs a real date. If one entry in the file has an invalid date, Fenmark tells you which entry it is and imports nothing. Correct the date in the file and start the import again.

An import stores all entries or none. If an error occurs, your journal stays as it was, and you can try again without duplicates.

## Large Files, Cancel and Lock

The size of the file has no limit, so you do not have to split it. The dialog shows how much of the file is read and how many entries are done.

- **Cancel** stops the import. Nothing is imported.
- **If the journal locks during the import, the import stops and nothing is imported.** This includes the automatic lock. The unlock screen then tells you that the import stopped. Before a long import, check the lock settings in **Preferences → Security**.
- You can run one import or export at a time.
- The import stops before your disk is full: at least 200 MB stay free.

One entry, with its pictures, can have up to 256 MB. Import plugins with the older form of a script can read files of up to 100 MB (see [Plugins](/docs/plugins/)).

## Pictures That Cannot Be Read

A picture in the file can be damaged, or larger than 20 MB, 32,768 pixels for each side or 120 million pixels in total. The import then stops, names the entry, and imports nothing. Click **Import without the unreadable pictures** to start again. Fenmark leaves out only these pictures, puts a short note in their place, and lists them at the end.

## Migrating from Mini Diary

Mini Diary users can migrate all their entries to Fenmark:

1. Open Mini Diary and export your journal as JSON.
2. Open Fenmark and select **Import...** in the `⋮` menu.
3. Select **Mini Diary JSON** from the format dropdown.
4. Choose the exported file.

All your entries will be imported with their original dates preserved.

## Custom Import Formats via Plugins

If your source application is not in the built-in list, you can write a custom Rhai import plugin and install it in **Preferences → Plugins**. See the [Plugins](/docs/plugins/) section for details.
