---
title: Plugins
slug: plugins
description: Extend Fenmark with Rhai script plugins for custom import and export formats. Covers the plugins folder, writing your first plugin, and API helpers.
order: 7
updated: 2026-12-23
tags: plugins, Rhai, import, export, customization
---

## What Are Plugins?

Fenmark supports custom import and export formats through Rhai script plugins. Rhai is a simple, sandboxed scripting language that runs inside the app. You can write a plugin to handle any file format that the built-in options do not cover.

Plugins appear in the Import and Export overlay dropdowns alongside the built-in formats.

![Export Entries dialog with a custom plugin format, "Plain Text Timeline", selected in the Format dropdown](/assets/docs/plugins-01-export-dropdown.webp "A Rhai plugin listed alongside the built-in export formats")

## Where Is the Plugins Folder?

The `plugins/` folder is shared across all journals and lives in the app data directory (this location is fixed and does not change when you configure a different journal path in Preferences):

- **Windows**: `%APPDATA%\com.minidiarium\plugins\`
- **macOS**: `~/Library/Application Support/com.minidiarium/plugins/`
- **Linux**: `~/.local/share/com.minidiarium/plugins/`

A `README.md` file with templates and API documentation is auto-generated in the plugins folder on first launch. If you previously had `.rhai` scripts in a per-journal `plugins/` folder, they are copied to this central location one time, on first launch after upgrading. Fenmark does not look in the per-journal folder again.

## Writing a Plugin

Each plugin is a single `.rhai` file with a metadata comment header and one entry-point function.

### Import Plugin

```rhai
// @name: My Custom Format
// @type: import
// @extensions: json

fn parse(content) {
    let data = parse_json(content);
    let entries = [];
    for item in data {
        entries += #{
            date: item.date,       // must be YYYY-MM-DD
            title: item.title,
            text: item.body,       // should be HTML
        };
    }
    entries
}
```

### Export Plugin

```rhai
// @name: Plain Text
// @type: export
// @extensions: txt

fn format_entries(entries) {
    let output = "";
    for entry in entries {
        output += entry.date + " - " + entry.title + "\n";
        output += html_to_markdown(entry.text) + "\n\n";
    }
    output
}
```

## Header Keys

The header is the block of `//` comment lines at the top of the file. It ends at the first line of code.

| Key | Required | Description |
|-----|----------|-------------|
| `@name` | Yes | The name in the Import and Export dialogs |
| `@type` | Yes | `import` or `export` |
| `@extensions` | No | File extensions, separated by commas |
| `@id` | No | A fixed ID for the plugin: 1 to 64 lowercase letters, digits and hyphens. Without it, the file name is the ID |
| `@version` | No | The version of the plugin |
| `@author` | No | Who wrote the plugin |
| `@description` | No | One line about what the plugin does |
| `@homepage` | No | A web address that starts with `https://` or `http://`, without spaces |
| `@min_app_version` | No | The oldest Fenmark version that can run the plugin, for example `0.11.0` |

Fenmark does not verify these values. They are claims of the file.

## When a Plugin Does Not Load

Fenmark reads the plugins folder when it starts. It leaves out a script that:

- has no `@name` or `@type`, or has a key with a value that is not valid
- has a syntax error, or does not define its entry-point function with one parameter
- needs a newer version of Fenmark
- has an `@id` that is the ID of a built-in plugin, for example `json`, or that starts with `builtin`
- has the same ID as another script. Fenmark then loads the file that is named after the ID (`my-plugin.rhai` for `my-plugin`), or else the first file by name

The other plugins still load. The [debug dump](/docs/preferences/#debug-dump) lists the ID of each script that did not load and a code for the reason.

## Available Helper Functions

| Function | Description |
|----------|-------------|
| `parse_json(string)` | Parse a JSON string into a map or array |
| `count_words(string)` | Count words in a string |
| `now_rfc3339()` | Current timestamp in RFC 3339 format |
| `html_to_markdown(string)` | Convert HTML to Markdown |

## Rules and Limitations

![Diagram of the plugin sandbox boundary: a Rhai script has no file system or network access, and can only exchange plain text with the Import and Export dialogs](/assets/docs/diagrams/plugins-sandbox-boundary.svg "The plugin sandbox boundary")

- Import scripts must define `fn parse(content)` returning an array of entry maps.
- Export scripts must define `fn format_entries(entries)` returning a string. (`export` is a reserved word in Rhai, so the function is named `format_entries`.)
- The `date` field must be a real date in `YYYY-MM-DD` format. One bad date stops the import before anything is stored.
- The `text` field should contain HTML (the editor uses HTML internally). HTML that the editor does not support is removed, and so are images that are not embedded as `data:` URIs.
- Scripts run in a sandbox: no file system access, no network access.
- Fenmark does not load a script that uses `import` or `eval`. `sleep` stops the script with an error, and `print` and `debug` do nothing.
- Scripts are limited to 1,000,000 operations to prevent infinite loops.
- A script file can have up to 1 MiB, and one value can hold up to 100 MB of text and 1,000,000 array items or map fields, nested values included.
- **Tags are not currently passed to Rhai export scripts.** Each entry map contains `date`, `title`, `text`, `word_count`, `date_created`, and `date_updated`. Tag support for Rhai plugins will be added in a future release.

## Official Example

An official example plugin is included in the repository at `docs/user-plugins/plain-text-timeline.rhai`.
