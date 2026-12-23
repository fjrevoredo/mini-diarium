# User Plugin Guide (Rhai)

This guide is for users writing local `.rhai` import/export plugins.

This file is also the source of `{app_data_dir}/plugins/README.md`. Fenmark writes that copy and replaces it when it is different, so do not keep your own notes in it.

This guide covers both plugin types:

1. **Import plugins** (`@type: import`, `fn parse()`)
2. **Export plugins** (`@type: export`, `fn format_entries()`)

Use this together with:

- `docs/USER_GUIDE.md` (general user docs)
- `PHILOSOPHY.md` (project constraints and boundaries)

## Official Example in This Folder

Mini Diarium ships an official example user plugin in this same folder:

- `docs/user-plugins/plain-text-timeline.rhai`

This is an **export** example. Import plugins are equally supported; see sections below for import contract and testing.

Use this file as your starting point for export plugins. It demonstrates:

1. Required metadata header
2. Correct export entry-point function (`format_entries`)
3. Safe use of helper functions (`html_to_markdown`)
4. Deterministic, portable output formatting

To share a plugin, or to find reviewed plugins of other people, see the [plugin catalog](https://fenmark.app/plugins/) and its [repository](https://github.com/fjrevoredo/fenmark-plugins).

## Philosophy Alignment (Required)

User plugins should stay aligned with Mini Diarium's philosophy:

1. **Local-only by design**: no network behavior.
2. **Local files**: a plugin is one file that you control. It works without a website, and Mini Diarium never connects to a plugin catalog.
3. **Easy in, easy out**: prefer open/portable formats.
4. **Focused scope**: journaling import/export, not unrelated app behavior.
5. **Simple is good**: small, explicit scripts are easier to audit.

## Required Script Contract

Each plugin is one `.rhai` file with metadata comments.

Required metadata:

1. `// @name: ...`
2. `// @type: import` or `// @type: export`

Optional metadata:

1. `// @extensions: json,txt,...`
2. `// @id: my-plugin`: a fixed ID of 1 to 64 lowercase letters, digits and hyphens. Without it, the file name is the ID. Two scripts cannot have the same ID, and `@id` cannot be the ID of a built-in plugin (for example `json`) or start with `builtin`.
3. `// @version: 1.0.0`
4. `// @author: ...`
5. `// @description: ...`
6. `// @homepage: https://...`
7. `// @min_app_version: 0.11.0`: Fenmark does not load the script in an older version.

Required entry points:

1. Import plugin: `fn parse()`. It reads the file in parts and gives each entry to `add_entry`.
2. Export plugin: `fn format_entries()`. It gets one entry at a time and gives the text to `write`.
3. Do not use `fn export(...)` for exports (`export` is reserved in Rhai).

These forms work with files and journals of any size, because the script holds only one entry in memory. They need Fenmark 0.11.0, so add `// @min_app_version: 0.11.0`.

### Functions for `parse()`

| Function | Result |
|---|---|
| `read_line()` | The next line without its line end, or `()` at the end of the file. An empty line is `""`. The largest line has 32 MiB. |
| `read(n)` | The next `n` characters, or fewer at the end of the file, then `()`. `n` is from 1 to 8,000,000. |
| `add_entry(entry)` | Checks one entry map and gives it to the journal. |

`parse()` must not return a list. The file must be UTF-8 text.

### Functions for `format_entries()`

| Function | Result |
|---|---|
| `next_entry()` | The next entry map, from the oldest date to the newest, or `()` after the last entry. An entry can have up to 99 MB. |
| `write(text)` | Adds text to the end of the export file. |

`format_entries()` must not return a text.

### All or nothing

An import stores all entries or none. An export replaces the file only after the script ends without an error. The user can cancel at any time, and a lock of the journal also stops the script. `try` cannot catch a cancel or an error of these five functions.

### The older forms

`fn parse(content)` gets the complete file as text and returns an array of entry maps. `fn format_entries(entries)` gets all entries as an array and returns the complete text. Both keep working. They hold everything in memory, so the file, or the titles and texts of all entries, can have up to 100 MB. A long list also makes the script slow.

If a script has both forms, Fenmark 0.11.0 uses the one without a parameter, and older versions use the other one. Leave `@min_app_version` out of such a script.

## Data Requirements

Import maps, for `add_entry` and for the list of `parse(content)`:

1. `date` is required and must be `YYYY-MM-DD`.
2. `title` should be a string (can be empty).
3. `text` should be HTML (TipTap-compatible).
4. `tags` is optional: an array of names, for example `["travel", "work"]`. Fenmark creates missing tags and uses a tag with the same name again, without a difference between upper and lower case. `()` means no tags. Any other value stops the import.

Export entry maps include:

1. `date`
2. `title`
3. `text`
4. `word_count`
5. `date_created`
6. `date_updated`
7. `font_family` and `font_size`, only if the entry has its own font

Entries from `next_entry()` also include:

1. `tags`: an array of names in alphabetical order
2. `attachments`: an array of maps with `id`, `name`, `mime_type` and `byte_size`. A script never gets the content of an attachment. In `text`, a reference to an attachment is a `span` with the attribute `data-attachment-ref`, which holds the `id`.

Pictures are `data:` URIs in `text`.

## Available Helper Functions

Plugins can call:

1. `parse_json(string)`
2. `count_words(string)`
3. `now_rfc3339()`
4. `html_to_markdown(string)`

## Security and Runtime Constraints

Scripts run in a sandbox:

1. No filesystem access from Rhai script code.
2. No network access from Rhai script code.
3. Fenmark does not load a script that uses `import` or `eval`. Put all code in one file.
4. `sleep` stops the script with an error.
5. `print` and `debug` do nothing. To find a mistake, return the value in the output of the script.
6. A script can run as long as it needs. The user sees the progress and can cancel. Fenmark also stops an import or export before the disk is full.
7. These limits apply to each script:
   - Script file: 1 MiB
   - Text in one value, nested values included: 100 MB
   - Array items or map fields in one value, nested values included: 1,000,000

Fenmark checks each entry of an import script:

1. Each `date` must be a real date in the format `YYYY-MM-DD`. One bad date stops the import, and nothing is stored.
2. HTML that the editor does not support is removed from `text`. This includes scripts, style elements, event handlers and links to images on the internet. Embed images as `data:` URIs (PNG, JPEG, GIF, WebP or BMP). An image can have up to 20 MB, 32,768 pixels for each side and 120 million pixels in total. If Fenmark cannot read an image, the import stops, and the user can start it again without such images.
3. Escape `&`, `<` and `>` in plain text that you put into `text`, or parts of it can be removed as HTML.

Important:

1. Exported files are plaintext unless you encrypt them separately.
2. Keep secrets out of exported files and logs.

## Install a Plugin

1. Open **Preferences → Plugins**. On the unlock screen, click **Plugins**.
2. Click **Install from file…** and select the `.rhai` file.
3. Check the details. They come from the file, and Fenmark does not verify them. Click **View script** to read the script.
4. Click **Install**, or **Replace** if a plugin with the same ID is installed.

A restart is not necessary. If the script has an error, Fenmark shows the reason and installs nothing.

While you write a script, you can also edit it in the plugins folder and click **Reload plugins** after each change. **Open plugins folder** opens the folder:

- Windows: `%APPDATA%\com.minidiarium\plugins\`
- macOS: `~/Library/Application Support/com.minidiarium/plugins/`
- Linux: `~/.local/share/com.minidiarium/plugins/`
- Linux (Flatpak): `~/.var/app/io.github.fjrevoredo.mini-diarium/data/com.minidiarium/plugins/`

## How To Test the Official Export Example Plugin

Use this flow to validate `plain-text-timeline.rhai` end-to-end.

1. Install `docs/user-plugins/plain-text-timeline.rhai` (see [Install a Plugin](#install-a-plugin)).
2. Click the **⋮** menu in the header, select **Export...**, and select **Plain Text Timeline** as the format.
3. Export to a `.txt` file and verify:
   - each block starts with `YYYY-MM-DD | title`
   - empty titles show `(untitled)`
   - entry body is Markdown-converted text
   - entries are separated by `---`

## How To Test Import Plugins

Use this flow to validate any import plugin you create.

1. Install your import `.rhai` file (see [Install a Plugin](#install-a-plugin)).
2. Prepare a small input file matching your plugin's expected format (start with 1-2 entries).
3. Click the **⋮** menu in the header and select **Import...**.
4. Select your import plugin from the format dropdown.
5. Select your input file and run import.
6. Verify results:
   - imported dates appear in the calendar
   - titles/content match expected transformation
   - a date that already has an entry gets one more entry, and the old entry does not change
   - no malformed/empty entries were unexpectedly created

Safety recommendation:

1. Test imports first on a disposable diary or recent backup.
2. Increase sample size gradually after initial validation.

## Recommended Validation for Your Own Plugins (Both Types)

Before regular use (import or export):

1. Test with a tiny sample first (1-2 entries).
2. Test edge cases:
   - empty title
   - unicode/special characters
   - multiline rich-text content
3. Verify determinism if you need reproducible exports.
4. Re-open output in your target app/tool to confirm compatibility.

For import plugins specifically:

1. Start with one-entry fixtures, then larger files.
2. Verify the date format. An import always adds new entries, so a second import of the same file makes duplicates.

## Adapt the Official Example

Recommended workflow:

1. Copy `plain-text-timeline.rhai` to a new filename.
2. Change only `@name`, `@extensions`, and formatting rules first.
3. Keep the name of the function and the metadata structure unchanged.
4. Iterate in small steps and retest from the export overlay.

## Export Plugin Template

This template uses `next_entry` and `write`:

```rhai
// @name: Plain Text
// @type: export
// @extensions: txt
// @min_app_version: 0.11.0

fn format_entries() {
    let entry = next_entry();
    while entry != () {
        write(entry.date + " - " + entry.title + "\n");
        write(html_to_markdown(entry.text) + "\n\n");
        entry = next_entry();
    }
}
```

## Import Plugin Templates

### One entry for each line

This template uses `read_line` and `add_entry`:

```rhai
// @name: JSON Lines
// @type: import
// @extensions: jsonl
// @min_app_version: 0.11.0

// Each line of the file is one entry, for example:
// {"date": "2024-01-05", "title": "Friday", "text": "<p>Hello</p>"}
fn parse() {
    let line = read_line();
    while line != () {
        if line != "" {
            let item = parse_json(line);
            add_entry(#{
                date: item.date,       // must be YYYY-MM-DD
                title: item.title,
                text: item.text,       // should be HTML
            });
        }
        line = read_line();
    }
}
```

### Another separator than a line

This template uses `read`. A separator can be cut at the end of a part, so the last piece stays in `rest` until the next part arrives:

```rhai
// @name: Separated Records
// @type: import
// @extensions: txt
// @min_app_version: 0.11.0

// One record looks like this: 2024-01-05;Friday;Any text###
fn add_record(record) {
    record.trim();
    if record == "" { return; }
    let fields = record.split(";", 3);
    let text = fields[2];
    text.replace("&", "&amp;");
    text.replace("<", "&lt;");
    text.replace(">", "&gt;");
    add_entry(#{ date: fields[0], title: fields[1], text: "<p>" + text + "</p>" });
}

fn parse() {
    let rest = "";
    let part = read(100000);
    while part != () {
        let records = (rest + part).split("###");
        rest = records.pop();
        for record in records { add_record(record); }
        part = read(100000);
    }
    add_record(rest);
}
```

### A JSON file

`parse_json` needs the complete text, so a file with one JSON value uses the older form and can have up to 100 MB:

```rhai
// @name: My Import
// @type: import
// @extensions: json

fn parse(content) {
    let data = parse_json(content);
    let entries = [];
    for item in data {
        entries.push(#{
            date: item.date,
            title: item.title,
            text: item.text,
        });
    }
    entries
}
```
