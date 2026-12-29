# Import from toolittle Tagebuch (RTF)

[`toolittle-tagebuch-rtf.rhai`](toolittle-tagebuch-rtf.rhai) imports the German RTF export of the Windows diary "toolittle Tagebuch" into Fenmark.

## Install the plugin

In Fenmark 0.11.0 or later, open **Preferences → Plugins**, click **Install from file…**, and select `toolittle-tagebuch-rtf.rhai`.

## Import an export

1. Export the diary from toolittle Tagebuch as RTF. One file can hold many years.
2. Try the first file in a new, empty journal.
3. Open **Import** in Fenmark, select **toolittle Tagebuch (RTF)**, and choose the file.
4. Compare the number of entries and a few dates with the original.

Each import adds new entries. If you import the same file twice, every entry exists twice.

## Supported layout

The script was made and tested with real German exports, directly from toolittle Tagebuch. Other versions or languages of toolittle can have another layout. The files in `samples/` are invented.

| In the export | In Fenmark |
|---|---|
| Underlined, colored date line such as `Montag, 2. Juni 2025` | Starts a new entry on that date |
| Line in the color of the date, such as `Alltag`, `Arbeit`, or `Garten` | Heading, also when the section is empty. The bullet of the option "mit Aufzählungspunkten" is left out |
| Text in any other color | Paragraphs. One blank line starts a new paragraph, and a line without a blank line before it stays in the same paragraph |
| Bold, italic, underline, strikethrough | Kept |
| Two entries with the same date | Two entries |

Windows-1252 characters (umlauts, `ß`, `€`, German quotation marks) and Unicode characters are read.

## Limitations

- **Pictures are not imported.** The mood and weather icons at the start of an entry are left out without a note. Every other picture or embedded object leaves the text `[Bild nicht importiert]` at its place.
- Fonts, text sizes, colors, and alignment are not kept. Lists and tables become plain text, and a link keeps its text but not its address.
- A line of your own text that has the color of the date headings becomes a heading.
- Entries have no title, because the export has none.
- Characters of other code pages are read only if the file stores them as Unicode, which Word does.

## Error messages

Fenmark stores all entries of the file or none. After an error, the journal has no new entries.

| Message | Cause |
|---|---|
| `This file is not an RTF document` | Another file type, for example DOCX or PDF |
| `No date heading was found` | The export has another layout or language |
| `The file has text before the first date heading` | The export has another layout or language, or a cover text |
| `The date heading after the entry of ... is not valid` | The date does not exist, or the weekday does not match |
| `The RTF file is damaged or not complete` | The export or the copy of the file was interrupted |
| `The text encoding of this RTF file is not supported` | The file does not use Windows-1252 |
| `This RTF file contains raw binary data` | The file stores pictures in a form that the script cannot read |

A long diary can take a minute or more. Fenmark shows the progress, and you can cancel.
