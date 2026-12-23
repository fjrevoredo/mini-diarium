// @name: Plain Text Timeline
// @type: export
// @extensions: txt
// @min_app_version: 0.11.0

fn format_entries() {
    let entry = next_entry();
    let first = true;

    while entry != () {
        if !first {
            write("\n---\n");
        }
        first = false;

        let title = if entry.title == "" { "(untitled)" } else { entry.title };
        write(entry.date + " | " + title + "\n");
        write(html_to_markdown(entry.text));

        entry = next_entry();
    }
}
