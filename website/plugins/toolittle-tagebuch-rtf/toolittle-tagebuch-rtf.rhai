// @id: toolittle-tagebuch-rtf
// @name: toolittle Tagebuch (RTF)
// @type: import
// @extensions: rtf
// @version: 1.1.0
// @author: Francisco J. Revoredo
// @description: Imports the German RTF export of the Windows diary toolittle Tagebuch.
// @homepage: https://github.com/fjrevoredo/fenmark-plugins/tree/main/plugins/toolittle-tagebuch-rtf
// @min_app_version: 0.11.0
//
// Imports the German RTF export of the Windows diary "toolittle Tagebuch".
// Supported layout and limitations: see the README of this plugin.
//
// The layout that this script reads, one block per diary entry:
//
//   Montag, 2. Juni 2025    underlined, in the heading color -> starts a new entry
//   (mood icon) (weather icon)     small pictures                   -> left out
//   Alltag                       in the heading color             -> <h2>, without its bullet
//   Text of the section ...        any other color                  -> <p>
//
// One call of a built-in string function costs about the same for 10 or for 10,000 characters.
// The parser therefore splits the text at "{", "}" and "\" and never walks through text or
// picture data character by character.

fn parse() {
    // Throwing again from here keeps the names of the inner functions out of the message.
    try { parse_rtf(); } catch (error) { throw error; }
}

// Reads the file in parts, so that a diary of many years needs no more memory than a short one.
fn parse_rtf() {
    let reader = new_reader();
    let rest = "";          // prepared text from the last "{" on, which can be incomplete
    let cut = "";           // a backslash at the end of a part, without its next character
    let first = true;
    let part = read(part_size());
    while part != () {
        if first {
            if part.starts_with("\uFEFF") { part = part.sub_string(1); }
            if !part.starts_with("{\\rtf") { throw not_rtf(); }
            check_encoding(part);
            first = false;
        }
        part = cut + part;
        cut = if ends_in_escape(part) { "\\" } else { "" };
        if cut != "" { part = part.sub_string(0, part.len - 1); }

        // Each "{" is now the start of a group, so the text can be cut there.
        let halves = (rest + replace_escapes(part)).split_rev("{", 2);
        rest = "{" + halves[0];
        // "\uE003" ends a control word at the cut. remove_noise() looks for the end of a word.
        if halves[1] != "" { reader.read_groups(halves[1] + "\uE003"); }
        part = read(part_size());
    }
    if first { throw not_rtf(); }
    reader.read_groups(rest + cut);

    if !reader.closed { throw damaged_file(); }
    reader.end_paragraph();
    reader.end_entry();
    if !reader.found {
        throw "No date heading was found. This script supports only the German RTF export of toolittle Tagebuch, with headings such as: Montag, 2. Juni 2025.";
    }
}

// Characters in one part of the file.
fn part_size() { 200_000 }

fn not_rtf() {
    "This file is not an RTF document. Select the RTF export of toolittle Tagebuch."
}

// An odd number of backslashes at the end: the last one belongs to the next character.
fn ends_in_escape(part) {
    let odd = false;
    let at = part.len - 1;
    while at >= 0 && part[at] == '\\' {
        odd = !odd;
        at -= 1;
    }
    odd
}

// ---- Preparation with built-in string functions ----

// Escaped characters become placeholders, so that the splits see only RTF syntax. finish_text()
// replaces them. The HTML characters are single placeholders because a \u character can drop
// the one character after it.
fn replace_escapes(part) {
    let rtf = part;
    rtf.replace("\\\\", "\uE000");
    rtf.replace("\\{", "\uE001");
    rtf.replace("\\}", "\uE002");
    rtf.replace("&", "\uE004");
    rtf.replace("<", "\uE005");
    rtf.replace(">", "\uE006");
    rtf.replace("\r", "\n");
    rtf.replace("\\\n", "\\par ");
    check_binary(rtf);
    rtf
}

// Word writes about 20 control words before each piece of text, and most of them have no
// meaning here (fonts, languages, revision numbers). Removing them from a whole part at
// once is much cheaper than reading each of them.
fn remove_noise(content) {
    let rtf = content;
    // A line break is not text. It matters only as the end of a control word.
    for next in ["\\", "{", "}"] { rtf.replace("\n" + next, next); }
    rtf.replace("{\n", "{");
    rtf.replace("}\n", "}");

    // Joins the property groups of a picture into one group.
    rtf.replace("}{\\sv ", " ");
    rtf.replace("}}{\\sp{\\sn ", " ");

    // "\uE003" ends a control word like a space does, and is removed from the text later.
    for word in noise_words(rtf) {
        let control = "\\" + word;
        rtf.replace(control + " ", "\uE003");
        for next in ["\\", "{", "}", "\uE003"] { rtf.replace(control + next, next); }
    }
    for pass in 0..5 { rtf.replace("\uE003\uE003", "\uE003"); }
    for next in ["\\", "{", "}"] { rtf.replace("\uE003" + next, next); }

    // "\uE007" marks each group that does not hold text of the diary.
    for word in skipped_groups() {
        for next in ["\\", "{", "}", " ", ";", "\n", "\uE003"] {
            let start = "\\" + word + next;
            rtf.replace("{" + start, "{\uE007" + start);
        }
    }
    rtf.replace("{\\*", "{\uE007\\*");
    rtf.replace("{\uE007\\*\\shppict", "{\\*\\shppict");
    rtf
}

// The different control words of the text that have no meaning for the import.
fn noise_words(rtf) {
    // The file header has many control words that do not occur in the text.
    let start = max(rtf.index_of("\\pard"), 0);
    let segments = rtf.sub_string(start).split("\\");
    segments.remove(0);
    segments.sort();
    segments.dedup();

    let meaning = words_with_meaning();
    let seen = #{};
    let noise = [];
    for segment in segments {
        let word = segment.split(" ", 2)[0];
        if word in seen { continue; }
        seen[word] = true;
        if word.len > 20 || word.starts_with("lsd") { continue; }
        let control = read_control(word);
        if control.text == "" && !(control.word in meaning) { noise.push(word); }
    }
    noise
}

fn words_with_meaning() {
    let words = symbol_words();
    for word in skipped_groups() { words[word] = true; }
    for word in [
        "", "hex", "u", "uc", "par", "sect", "page", "row", "plain", "cf", "shppict",
        "pntext", "listtext", "b", "i", "ul", "ulw", "uld", "uldb", "ulnone", "strike", "striked",
        "picwgoal", "pichgoal",
    ] {
        words[word] = true;
    }
    words
}

fn new_reader() {
    #{
        found: false,       // an entry was read
        // The entry that is being read.
        open: false, date: "", body: "", blank_lines: 0, section_start: true, heading_color: 0,
        // The paragraph that is being read. `color` is -1 for mixed colors.
        has_text: false, plain: "", html: "", run: "", run_format: 0, underlined: true, color: (),
        marker: "",         // the bullet or number that the RTF writer put before the paragraph
        marker_level: 0,    // the group level of the marker that is being read, 0 for none
        // The current style. `format` holds bits: 1 bold, 2 italic, 4 underline, 8 strikethrough.
        // `fallback` is the number of fallback characters after a \u character.
        style: #{ format: 0, color: 0, fallback: 1 },
        stack: [],          // the style outside of each open group
        skip_level: 0,      // the group level that is being skipped, 0 for none
        picture: (),        // the size of the picture that is being skipped
        pending: 0,         // fallback characters that are still to be dropped
        surrogate: "",      // the first half of a character above U+FFFF
        closed: false,      // the group of the document has ended
        known: #{},         // control words that were read before: segment -> result
        blank_groups: #{},  // groups with only blank lines: group -> number of lines
        symbols: symbol_words(),
        cp1252: cp1252_specials(),
    }
}

// ---- Reader. `this` is the map from new_reader(). ----

// Reads text that starts with "{" and ends before another "{" or at the end of the file.
fn read_groups(text) {
    if text == "" { return; }
    // Text of the diary can give thousands of different segments.
    if this.known.len > 2_000 { this.known.clear(); }
    if this.blank_groups.len > 2_000 { this.blank_groups.clear(); }
    let groups = remove_noise(text).split("{");
    groups.remove(0);
    for group in groups { this.read_group(group); }
}

// Reads the text from one "{" up to the next one.
fn read_group(group) {
    if this.skip_level > 0 && this.stays_skipped(group) { return; }
    let at_line_start = this.skip_level == 0 && this.plain == "" && this.marker == "";
    if at_line_start && group in this.blank_groups {
        this.blank_lines += this.blank_groups[group];
        return;
    }
    if this.closed { throw damaged_file(); }
    let lines_before = this.blank_lines;
    let level = this.stack.len;
    this.stack.push(this.style);

    let pieces = group.split("}");
    this.open_group(pieces.remove(0));
    for piece in pieces {
        this.close_group(piece);
        if this.closed { continue; }
        if this.skip_level == 0 { this.read_piece(piece); } else { this.read_picture(piece); }
    }

    if at_line_start && this.plain == "" && this.marker == "" && level == this.stack.len && group.ends_with("}") {
        let lines = this.blank_lines - lines_before;
        if lines > 0 && pieces.len == 1 { this.blank_groups[group] = lines; }
    }
}

// Counts the groups inside of a skipped group. Returns false if the skipped group ends here.
fn stays_skipped(group) {
    let level = this.stack.len + 2 - group.split("}").len;
    if level < this.skip_level { return false; }
    if level > this.stack.len { this.stack.push(this.style); } else { this.stack.truncate(level); }
    if this.picture != () { this.read_picture(group); }
    true
}

// Reads the first piece of a group, which decides if the group is skipped.
fn open_group(piece) {
    if this.skip_level > 0 { return; }
    if !piece.starts_with("\uE007") {
        this.read_piece(piece);
        return;
    }
    this.skip_level = this.stack.len;
    for word in ["\uE007\\pict", "\uE007\\object", "\uE007\\shp"] {
        if piece.starts_with(word) {
            this.picture = #{ width: 0, height: 0 };
            this.read_picture(piece);
        }
    }
}

// Keeps the size of the picture that is being skipped.
fn read_picture(piece) {
    if this.picture == () || !piece.contains("\\picwgoal") { return; }
    this.picture = #{
        width: this.number_after(piece, "\\picwgoal"),
        height: this.number_after(piece, "\\pichgoal"),
    };
}

fn close_group(piece) {
    if this.closed { throw damaged_file(); }
    this.pending = 0;
    if this.marker_level == this.stack.len { this.marker_level = 0; }
    let ends_skip = this.skip_level == this.stack.len;
    this.style = this.stack.pop();
    if this.stack.is_empty() {
        this.closed = true;
        if !is_blank(piece) { throw damaged_file(); }
    }
    if ends_skip {
        this.skip_level = 0;
        if this.picture != () && !this.is_icon() {
            this.add_styled_text("[Bild nicht importiert]", 0, 0);
        }
        this.picture = ();
    }
}

fn number_after(piece, word) {
    let start = piece.index_of(word);
    if start < 0 { return 0; }
    this.find_control(piece.sub_string(start + 1, 20)).number ?? 0
}

// Reads text and control words without braces.
fn read_piece(piece) {
    if piece == "" { return; }
    let segments = piece.split("\\");
    let text = segments.remove(0);
    if text != "" { this.add_text(text); }
    for segment in segments {
        let control = this.find_control(segment);
        this.apply(control);
        if control.text != "" { this.add_following_text(control.text); }
    }
}

fn find_control(segment) {
    let control = this.known[segment];
    if control == () { control = this.split_known(segment, "\uE003"); }
    if control == () { control = this.split_known(segment, " "); }
    if control == () {
        control = read_control(segment);
        if segment.len < 24 { this.known[segment] = control; }
    }
    control
}

// Reads text after a known control word without a look at each character.
fn split_known(segment, end) {
    let parts = segment.split(end, 2);
    if parts.len < 2 { return; }
    let control = this.known[parts[0]];
    if control == () || control.text != "" { return; }
    // After a symbol such as \'fc, a space is text.
    if end == " " && control.symbol { return; }
    control.text = parts[1];
    control
}

fn apply(control) {
    let number = control.number;
    switch control.word {
        "par" | "sect" | "page" | "row" => { this.pending = 0; this.end_paragraph(); }
        "b" => this.set_format(1, number),
        "i" => this.set_format(2, number),
        "ul" | "ulw" | "uld" | "uldb" => this.set_format(4, number),
        "ulnone" => this.set_format(4, 0),
        "strike" | "striked" => this.set_format(8, number),
        "plain" => { this.style.format = 0; this.style.color = 0; }
        "cf" => this.style.color = number ?? 0,
        "pntext" | "listtext" => this.marker_level = this.stack.len,
        "uc" => this.style.fallback = number ?? 1,
        "hex" => this.add_hex(number),
        "u" => this.add_unicode(number ?? 0),
        _ => {
            let symbol = this.symbols[control.word];
            if symbol != () { this.add_text(symbol); }
        }
    }
}

fn set_format(bit, number) {
    let format = this.style.format;
    if (format & bit) != 0 { format -= bit; }
    if number != 0 { format += bit; }
    this.style.format = format;
}

fn add_hex(code) {
    if this.pending > 0 {
        this.pending -= 1;
        return;
    }
    this.add_text(decode_cp1252(code, this.cp1252));
}

fn add_unicode(number) {
    let code = if number < 0 { number + 65536 } else { number };
    this.pending = this.style.fallback;
    if code >= 0xD800 && code < 0xDC00 {
        this.surrogate = "\\u" + to_hex(code);
        return;
    }
    let char = decode_unicode(this.surrogate, code);
    this.surrogate = "";
    this.add_text(char);
}

// Adds the text after a control word, without the fallback of a \u character.
fn add_following_text(following) {
    let text = following;
    if this.pending > 0 {
        text.replace("\n", "");
        text.replace("\uE003", "");
        let dropped = min(this.pending, text.len);
        this.pending -= dropped;
        text = text.sub_string(dropped);
    }
    this.add_text(text);
}

// ---- Document. `this` is the map from new_reader(). ----

fn add_text(text) {
    this.add_styled_text(text, this.style.format, this.style.color);
}

fn add_styled_text(raw, format, color) {
    let text = raw;
    text.replace("\n", "");
    text.replace("\uE003", "");
    if text == "" { return; }
    if this.marker_level > 0 {
        this.marker += text;
        return;
    }
    this.plain += text;
    if !is_blank(text) {
        this.has_text = true;
        if (format & 4) == 0 { this.underlined = false; }
        if this.color == () {
            this.color = color;
        } else if this.color != color {
            this.color = -1;
        }
    }

    if format != this.run_format {
        this.end_run();
        this.run_format = format;
    }
    this.run += text;
}

fn end_run() {
    if this.run == "" { return; }
    let html = this.run;
    let format = this.run_format;
    if (format & 8) != 0 { html = "<s>" + html + "</s>"; }
    if (format & 4) != 0 { html = "<u>" + html + "</u>"; }
    if (format & 2) != 0 { html = "<em>" + html + "</em>"; }
    if (format & 1) != 0 { html = "<strong>" + html + "</strong>"; }
    this.html += html;
    this.run = "";
}

fn end_paragraph() {
    if !this.has_text {
        this.blank_lines += 1;
    } else {
        this.end_run();
        this.place_paragraph();
        this.blank_lines = 0;
    }
    this.has_text = false;
    this.marker = "";
    this.plain = "";
    this.html = "";
    this.run = "";
    this.run_format = 0;
    this.underlined = true;
    this.color = ();
}

// Decides if the paragraph is a date heading, a section heading or text.
fn place_paragraph() {
    let date = this.heading_date();
    if date != () {
        this.end_entry();
        this.open = true;
        this.date = date;
        this.heading_color = this.color;
        return;
    }
    if !this.open {
        throw "The file has text before the first date heading. This layout is not supported.";
    }
    if this.is_section_heading() {
        let title = this.plain;
        title.trim();
        this.close_text();
        this.body += "<h2>" + title + "</h2>";
        return;
    }
    this.start_line();
    this.body += this.marker + this.html;
}

// The paragraphs of the export have no space between them, but those of Fenmark have. A line
// that follows directly therefore stays in the same paragraph, and one blank line becomes the
// space between two paragraphs. Only further blank lines become empty paragraphs.
fn start_line() {
    if this.section_start {
        // The export puts blank lines around each section. They do not belong to the text.
        this.body += "<p>";
        this.section_start = false;
    } else if this.blank_lines == 0 {
        this.body += "<br>";
    } else {
        this.body += "</p>";
        for line in 1..this.blank_lines { this.body += "<p></p>"; }
        this.body += "<p>";
    }
}

fn close_text() {
    if !this.section_start { this.body += "</p>"; }
    this.section_start = true;
}

fn is_section_heading() {
    this.color == this.heading_color && this.color != 0 && !this.underlined
}

fn end_entry() {
    if this.open {
        this.close_text();
        // An entry with only mood and weather still marks a day. The importer drops
        // an entry without any text, so the entry keeps one empty paragraph.
        let text = if this.body == "" { "<p></p>" } else { finish_text(this.body) };
        add_entry(#{ date: this.date, title: "", text: text });
        this.found = true;
    }
    this.open = false;
    this.body = "";
    this.section_start = true;
}

// The date of the current paragraph as YYYY-MM-DD, or () if it is not a date heading.
fn heading_date() {
    if !this.underlined { return; }
    if this.open && this.color != this.heading_color { return; }

    let line = this.plain;
    line.replace("\u00A0", " ");
    line.trim();
    let comma = line.index_of(",");
    if comma < 0 { return; }
    let weekday = weekday_number(line.sub_string(0, comma));
    if weekday == () { return; }

    let date = read_date(line.sub_string(comma + 1), weekday);
    if date == () {
        let place = if this.open { "after the entry of " + this.date } else { "at the start" };
        throw "The date heading " + place + " is not valid. Nothing was imported.";
    }
    date
}

// The mood and weather icons are small and stand before the text of the entry.
fn is_icon() {
    let width = this.picture.width;
    let height = this.picture.height;
    let small = width > 0 && width <= 600 && height > 0 && height <= 600;
    small && this.body == "" && !this.has_text
}

// ---- RTF syntax ----

// Splits the text after a backslash into control word, number and following text.
fn read_control(segment) {
    let first = segment.sub_string(0, 1);
    switch first {
        "'" => {
            let code = ();
            try { code = parse_int(segment.sub_string(1, 2), 16); } catch { throw damaged_file(); }
            return symbol_control("hex", code, segment.sub_string(3));
        }
        "~" => return symbol_control("nbsp", (), segment.sub_string(1)),
        "_" => return symbol_control("nbhyphen", (), segment.sub_string(1)),
        "-" | "*" | "|" | ":" => return symbol_control("", (), segment.sub_string(1)),
    }

    let letters = letter_count(segment);
    let end = letters;
    for char in segment.sub_string(letters) {
        if !is_number_char(char) || (char == '-' && end > letters) { break; }
        end += 1;
    }
    let number = ();
    if end > letters {
        try { number = parse_int(segment.sub_string(letters, end - letters)); } catch { }
    }
    let text = segment.sub_string(end);
    // One space ends the control word. It is not text.
    if text.starts_with(" ") { text = text.sub_string(1); }
    #{ word: segment.sub_string(0, letters), number: number, text: text, symbol: false }
}

fn symbol_control(word, number, text) {
    #{ word: word, number: number, text: text, symbol: true }
}

fn letter_count(text) {
    let count = 0;
    for char in text {
        if (char < 'a' || char > 'z') && (char < 'A' || char > 'Z') { break; }
        count += 1;
    }
    count
}

fn is_number_char(char) {
    char == '-' || (char >= '0' && char <= '9')
}

fn check_encoding(rtf) {
    if !rtf.contains("\\ansi")
        || (rtf.contains("\\ansicpg") && !rtf.contains("\\ansicpg1252")) {
        throw "The text encoding of this RTF file is not supported. Only Windows-1252 is supported.";
    }
}

fn check_binary(rtf) {
    // Raw binary data can contain braces, which would shift the group structure.
    for digit in "123456789" {
        if rtf.contains("\\bin" + digit) {
            throw "This RTF file contains raw binary data, which is not supported.";
        }
    }
}

// Groups without text of the diary. "\\*" marks more of them.
fn skipped_groups() {
    [
        "fonttbl", "colortbl", "stylesheet", "info", "filetbl", "nonshppict", "fldinst",
        "xe", "tc", "header", "headerl", "headerr", "headerf",
        "footer", "footerl", "footerr", "footerf", "pict", "object", "shp",
    ]
}

fn symbol_words() {
    #{
        tab: "\t", cell: "\t", line: "\uE008", nbsp: "\u00A0", nbhyphen: "\u2011",
        emdash: "\u2014", endash: "\u2013", bullet: "\u2022",
        lquote: "\u2018", rquote: "\u2019", ldblquote: "\u201C", rdblquote: "\u201D",
        emspace: "\u2003", enspace: "\u2002",
    }
}

fn damaged_file() {
    "The RTF file is damaged or not complete. Nothing was imported."
}

// ---- Characters ----

fn decode_cp1252(code, specials) {
    if code >= 0x80 && code < 0xA0 {
        return specials.sub_string(code - 0x80, 1);
    }
    decode_unicode("", code)
}

// The Windows-1252 characters 0x80 to 0x9F. The five codes without a character become U+FFFD.
fn cp1252_specials() {
    "\u20AC\uFFFD\u201A\u0192\u201E\u2026\u2020\u2021\u02C6\u2030\u0160\u2039\u0152\uFFFD\u017D\uFFFD"
        + "\uFFFD\u2018\u2019\u201C\u201D\u2022\u2013\u2014\u02DC\u2122\u0161\u203A\u0153\uFFFD\u017E\u0178"
}

// Rhai cannot make a character from a number, but the JSON parser can.
fn decode_unicode(surrogate, code) {
    switch code {
        38 => return "\uE004",
        60 => return "\uE005",
        62 => return "\uE006",
    }
    let hex = to_hex(code);
    while hex.len < 4 { hex = "0" + hex; }
    try {
        return parse_json("\"" + surrogate + "\\u" + hex + "\"");
    } catch {
        return "\uFFFD";
    }
}

// Replaces the placeholders from replace_escapes().
fn finish_text(html) {
    let text = html;
    text.replace("\uE000", "\\");
    text.replace("\uE001", "{");
    text.replace("\uE002", "}");
    text.replace("\uE004", "&amp;");
    text.replace("\uE005", "&lt;");
    text.replace("\uE006", "&gt;");
    text.replace("\uE008", "<br>");
    text
}

fn is_blank(text) {
    let rest = text;
    rest.replace("\u00A0", "");
    rest.replace("\u0000", "");
    rest.trim();
    rest == ""
}

// ---- Dates ----

fn weekday_number(name) {
    switch name {
        "Sonntag" => 0,
        "Montag" => 1,
        "Dienstag" => 2,
        "Mittwoch" => 3,
        "Donnerstag" => 4,
        "Freitag" => 5,
        "Samstag" | "Sonnabend" => 6,
    }
}

fn month_number(name) {
    switch name {
        "Januar" | "J\u00E4nner" => 1,
        "Februar" | "Feber" => 2,
        "M\u00E4rz" => 3,
        "April" => 4,
        "Mai" => 5,
        "Juni" => 6,
        "Juli" => 7,
        "August" => 8,
        "September" => 9,
        "Oktober" => 10,
        "November" => 11,
        "Dezember" => 12,
    }
}

// Reads "2. Juni 2025". Returns () if the date does not exist or has another weekday.
fn read_date(text, weekday) {
    let date_text = text;
    date_text.trim();
    let parts = date_text.split(" ");
    if parts.len != 3 || !parts[0].ends_with(".") || parts[2].len != 4 { return; }
    let month = month_number(parts[1]);
    if month == () { return; }

    let day = 0;
    let year = 0;
    try {
        day = parse_int(parts[0].sub_string(0, parts[0].len - 1));
        year = parse_int(parts[2]);
    } catch { return; }

    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if year < 1 || day < 1 || day > days[month - 1] { return; }

    // Sakamoto's method: January and February count as part of the year before.
    let y = if month < 3 { year - 1 } else { year };
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month - 1];
    let leap_days = y / 4 - y / 100 + y / 400;
    if (y + leap_days + shift + day) % 7 != weekday { return; }

    parts[2] + "-" + two_digits(month) + "-" + two_digits(day)
}

fn two_digits(number) {
    if number < 10 { "0" + number } else { "" + number }
}
