# Plain Text Timeline

Export plugin. Writes all entries to one `.txt` file, in the order in which Fenmark supplies them.

```
2026-01-02 | Walk in the park
The text of the entry.
---
2026-01-05 | (untitled)
The text of the next entry.
```

## What to expect

- Each entry starts with a line that has the date and the title. An entry without a title shows `(untitled)`.
- The text is converted to Markdown, so headings, lists, bold and italic text stay visible as Markdown characters.
- Tags, pictures and attached files are not exported.
- The file is not encrypted. Anyone who can open it can read it.

## Tested with

Invented entries: see [`samples/`](samples).
