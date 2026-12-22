# Import from toolittle Tagebuch (RTF)

[`toolittle-tagebuch-rtf.rhai`](toolittle-tagebuch-rtf.rhai) imports the German RTF export of the Windows diary "toolittle Tagebuch" into Fenmark.

## Install the script

1. Copy `toolittle-tagebuch-rtf.rhai` into the `plugins/` folder of the app data directory:
   - Windows: `%APPDATA%\com.minidiarium\plugins\`
   - macOS: `~/Library/Application Support/com.minidiarium/plugins/`
   - Linux: `~/.local/share/com.minidiarium/plugins/`
2. Restart Fenmark. Plugins load only at startup.

## Import an export

1. Export the diary from toolittle Tagebuch as RTF. For a long diary, export about three months at a time.
2. Try the first file in a new, empty journal.
3. Open **Import** in Fenmark, select **toolittle Tagebuch (RTF)**, and choose the file.
4. Compare the number of entries and a few dates with the original.

Each import adds new entries. If you import the same file twice, every entry exists twice.

## Supported layout

The script was made from one real German export that was saved again with Microsoft Word. An export without that step has not been checked with a real file.

| In the export | In Fenmark |
|---|---|
| Underlined, colored date line such as `Mittwoch, 23. Dezember 2026` | Starts a new entry on that date |
| Line in the color of the date, such as `Privates`, `Berufliches`, or `Gesundheit` | Heading, also when the section is empty |
| Text in any other color | Paragraphs, with the blank lines between them |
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

The script reads the complete file before Fenmark adds the first entry. After an error, the journal has no new entries.

| Message | Cause |
|---|---|
| `This file is not an RTF document` | Another file type, for example DOCX or PDF |
| `No date heading was found` | The export has another layout or language |
| `The file has text before the first date heading` | The export has another layout or language, or a cover text |
| `The date heading after the entry of ... is not valid` | The date does not exist, or the weekday does not match |
| `The RTF file is damaged or not complete` | The export or the copy of the file was interrupted |
| `The text encoding of this RTF file is not supported` | The file does not use Windows-1252 |
| `Too many operations` | The file has too many entries for one import. Export a shorter period |

Scripts may use 1,000,000 operations. In a test with short entries saved by Word, 180 days fitted and 240 did not. Long entries with many paragraphs lower this number. Large pictures make the import slow, because the script has to skip their data.
