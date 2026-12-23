# Plugins

> Extend Fenmark with Rhai script plugins for custom import and export formats. Covers the plugins folder, writing your first plugin, and API helpers.

Source: https://fenmark.app/docs/plugins/

## What Are Plugins?

Fenmark supports custom import and export formats through Rhai script plugins. Rhai is a simple, sandboxed scripting language that runs inside the app. You can write a plugin to handle any file format that the built-in options do not cover.

Plugins appear in the Import and Export overlay dropdowns alongside the built-in formats.

![Export Entries dialog with a custom plugin format, "Plain Text Timeline", selected in the Format dropdown](https://fenmark.app/assets/docs/plugins-01-export-dropdown.webp "A Rhai plugin listed alongside the built-in export formats")

## Install and Manage Plugins

Open **Preferences → Plugins**. You can also click **Plugins** on the unlock screen, because plugins belong to the app and not to a journal. The screen lists the installed plugins, the built-in plugins, and the scripts that did not load.

To find reviewed plugins, click **Find more plugins**. It opens the [plugin catalog](https://fenmark.app/plugins/) in your browser. Fenmark itself does not connect to it.

To install a plugin:

1. Click **Install from file…** and select the `.rhai` file.
2. Check the details: name, type, version, author, file types, description, website and ID. They come from the file itself. **Fenmark does not verify them.**
3. Click **View script** to read the script. Hidden characters, for example characters that change the reading direction, show as codes such as `[U+202E]`.
4. Click **Install**. If a plugin with the same ID is installed, the button is **Replace**, and the dialog shows the name and the version of the installed plugin.

Fenmark copies the file into the plugins folder. The plugin is available in the Import and Export dialogs at once.

**An export plugin can read every entry that you export with it**, and it decides what goes into the export file. Install a plugin only if you trust its source.

To remove a plugin, click **Remove** in its row and confirm. Fenmark deletes every file with the ID of the plugin from the plugins folder, and the question names the other files. You cannot remove built-in plugins.

If you add, change or delete files in the plugins folder yourself, click **Reload plugins**. Fenmark does not watch the folder.

## Where Is the Plugins Folder?

Click **Open plugins folder** in **Preferences → Plugins** to open it. In the Flatpak version, this button may show an error. Open the folder from the list below in your file manager, or use **Install from file**, which works without the folder.

The `plugins/` folder is shared across all journals and lives in the app data directory (this location is fixed and does not change when you configure a different journal path in Preferences):

- **Windows**: `%APPDATA%\com.minidiarium\plugins\`
- **macOS**: `~/Library/Application Support/com.minidiarium/plugins/`
- **Linux**: `~/.local/share/com.minidiarium/plugins/`
- **Linux (Flatpak)**: `~/.var/app/io.github.fjrevoredo.mini-diarium/data/com.minidiarium/plugins/`

A `README.md` file with templates and API documentation is in the plugins folder. Fenmark generates it and keeps it up to date, so do not keep your own notes in it. If you previously had `.rhai` scripts in a per-journal `plugins/` folder, they are copied to this central location one time, on first launch after upgrading. Fenmark does not look in the per-journal folder again.

## Writing a Plugin

Each plugin is a single `.rhai` file with a metadata comment header and one entry-point function.

### Import Plugin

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

### Export Plugin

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

Fenmark reads the plugins folder when it starts and after each change in **Preferences → Plugins**. It leaves out a script that:

- has no `@name` or `@type`, or has a key with a value that is not valid
- has a syntax error, or does not define its entry-point function, `parse` or `format_entries`, with at most one parameter
- needs a newer version of Fenmark
- has an `@id` that is the ID of a built-in plugin, for example `json`, or that starts with `builtin`
- has the same ID as another script. Fenmark then loads the file that is named after the ID (`my-plugin.rhai` for `my-plugin`), or else the first file by name

The other plugins still load. **Preferences → Plugins** shows each script that did not load, with the reason. The [debug dump](https://fenmark.app/docs/preferences/#debug-dump) lists the ID of each script that did not load and a code for the reason.

## Available Helper Functions

| Function | Description |
|----------|-------------|
| `parse_json(string)` | Parse a JSON string into a map or array |
| `count_words(string)` | Count words in a string |
| `now_rfc3339()` | Current timestamp in RFC 3339 format |
| `html_to_markdown(string)` | Convert HTML to Markdown |
| `read_line()` | Import: the next line of the file, or `()` at the end |
| `read(n)` | Import: the next `n` characters, or `()` at the end |
| `add_entry(entry)` | Import: add one entry map |
| `next_entry()` | Export: the next entry map, or `()` after the last entry |
| `write(text)` | Export: add text to the export file |

## Rules and Limitations

![Diagram of the plugin sandbox boundary: a Rhai script has no file system or network access, and can only exchange plain text with the Import and Export dialogs](https://fenmark.app/assets/docs/diagrams/plugins-sandbox-boundary.svg "The plugin sandbox boundary")

- Import scripts define `fn parse()`, and export scripts define `fn format_entries()`. (`export` is a reserved word in Rhai.) These forms need Fenmark 0.11.0 and work with files and journals of any size.
- The older forms still work: `fn parse(content)` returns an array of entry maps, and `fn format_entries(entries)` returns a string. They can use up to 100 MB of text. If a script has both forms, Fenmark uses the one without a parameter.
- The `date` field must be a real date in `YYYY-MM-DD` format. One bad date stops the import, and nothing is stored.
- The `text` field should contain HTML (the editor uses HTML internally). HTML that the editor does not support is removed, and so are images that are not embedded as `data:` URIs.
- The `tags` field of an imported entry is optional. It is an array of names, for example `["travel", "work"]`. Fenmark creates missing tags. `()` means no tags, and any other value stops the import.
- Scripts run in a sandbox: no file system access, no network access.
- Fenmark does not load a script that uses `import` or `eval`. `sleep` stops the script with an error, and `print` and `debug` do nothing.
- A script can run as long as it needs. You see the progress and can cancel, and a lock of the journal also stops the script.
- A script file can have up to 1 MiB, and one value can hold up to 100 MB of text and 1,000,000 array items or map fields, nested values included.
- In an export, each entry map contains `date`, `title`, `text`, `word_count`, `date_created` and `date_updated`. Entries from `next_entry()` also contain `tags` and `attachments` (`id`, `name`, `mime_type` and `byte_size`). A script never gets the content of an attachment.

## Reviewed Plugins

The [plugin catalog](https://fenmark.app/plugins/) holds free plugins for Fenmark 0.11.0 or later. Every version is reviewed as source code, which lowers the risk but is not a guarantee. Download a `.rhai` file there and install it in **Preferences → Plugins**. Fenmark cannot tell you about a new version, because it never goes online: compare the version in the app with the catalog.

The source of all plugins in the catalog is in the [plugin repository](https://github.com/fjrevoredo/fenmark-plugins). To submit your own plugin, read its [contribution guide](https://github.com/fjrevoredo/fenmark-plugins/blob/main/CONTRIBUTING.md).

## Official Example

An official example plugin is included in the repository at `docs/user-plugins/plain-text-timeline.rhai`.
