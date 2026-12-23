// @id: plain-text-timeline
// @name: Plain Text Timeline
// @type: export
// @extensions: txt
// @version: 1.0.0
// @author: Francisco J. Revoredo
// @description: Writes all entries to one text file, with a date and title line above each entry.
// @homepage: https://github.com/fjrevoredo/fenmark-plugins/tree/main/plugins/plain-text-timeline
// @min_app_version: 0.11.0

fn format_entries(entries) {
    let output = "";
    let first = true;

    for entry in entries {
        if !first {
            output += "\n---\n";
        }
        first = false;

        let title = if entry.title == "" { "(untitled)" } else { entry.title };
        output += entry.date + " | " + title + "\n";
        output += html_to_markdown(entry.text);
    }

    output
}
