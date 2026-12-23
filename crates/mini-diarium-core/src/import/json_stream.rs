//! Reads a JSON import file one entry at a time, so that the memory for it does not depend on
//! the size of the file.

use super::{tag_bytes, text_too_large, AddEntry, ImportReader, ImportedEntry, MAX_TEXT_BYTES};
use serde::de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::io::{self, BufReader, Read};
use std::marker::PhantomData;

/// The object at the top of an import file.
pub(super) trait Root {
    /// Reads the value of `key` from `map`, or returns `false` to ignore it.
    fn member<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error>;
}

/// Reads a complete file. `format` is the name of the format in an error message.
pub(super) fn read_object(
    input: ImportReader,
    format: &str,
    root: &mut impl Root,
) -> Result<(), String> {
    // The buffer is outside, because the JSON parser reads single bytes.
    let input = BufReader::with_capacity(64 * 1024, TextLimit::new(input));
    let mut json = serde_json::Deserializer::from_reader(input);
    json.deserialize_map(RootVisitor(root))
        .and_then(|()| json.end())
        .map_err(|error| {
            if error.is_io() {
                let error = io::Error::from(error);
                // Only `TextLimit` puts an error of its own into the reader.
                return match error.get_ref() {
                    Some(limit) => limit.to_string(),
                    None => super::reader::read_error(error),
                };
            }
            parse_error(format, error)
        })
}

pub(super) fn parse_error(format: &str, error: impl fmt::Display) -> String {
    format!("Failed to parse {format}: {error}")
}

struct RootVisitor<'a, R>(&'a mut R);

impl<'de, R: Root> Visitor<'de> for RootVisitor<'_, R> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object with the entries")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if !self.0.member(&key, &mut map)? {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

/// Notes that a member of the top object was read. A second one is an error.
pub(super) fn only_once<E: Error>(seen: &mut bool, name: &'static str) -> Result<(), E> {
    if std::mem::replace(seen, true) {
        return Err(E::duplicate_field(name));
    }
    Ok(())
}

/// Reads an array and gives each item, converted to an entry, to `add`.
pub(super) struct EntryList<'a, 'b, T> {
    add: &'a mut AddEntry<'b>,
    convert: fn(T) -> Option<ImportedEntry>,
    item: PhantomData<T>,
}

impl<'a, 'b, T> EntryList<'a, 'b, T> {
    /// `convert` returns `None` for an item that the import leaves out.
    pub(super) fn new(add: &'a mut AddEntry<'b>, convert: fn(T) -> Option<ImportedEntry>) -> Self {
        Self {
            add,
            convert,
            item: PhantomData,
        }
    }
}

impl<'de, T: Deserialize<'de>> DeserializeSeed<'de> for EntryList<'_, '_, T> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, T: Deserialize<'de>> Visitor<'de> for EntryList<'_, '_, T> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of entries")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while let Some(item) = items.next_element::<T>()? {
            if let Some(entry) = (self.convert)(item) {
                (self.add)(entry).map_err(A::Error::custom)?;
            }
        }
        Ok(())
    }
}

/// Refuses a JSON file with a text that is too long, before the parser collects that text.
struct TextLimit<R> {
    inner: R,
    in_text: bool,
    escaped: bool,
    length: usize,
}

impl<R> TextLimit<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            in_text: false,
            escaped: false,
            length: 0,
        }
    }

    fn scan(&mut self, bytes: &[u8]) -> io::Result<()> {
        for &byte in bytes {
            if self.in_text {
                self.length += 1;
                if self.length > MAX_TEXT_BYTES + 1 {
                    return Err(io::Error::other(text_too_large()));
                }
            }
            match byte {
                _ if self.escaped => self.escaped = false,
                b'\\' => self.escaped = self.in_text,
                b'"' => {
                    self.in_text = !self.in_text;
                    self.length = 0;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl<R: Read> Read for TextLimit<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buf)?;
        self.scan(&buf[..count])?;
        Ok(count)
    }
}

/// The tag names of an entry. `null` means none, and blank names are left out.
#[derive(Default)]
pub(super) struct TagNames(pub(super) Vec<String>);

impl<'de> Deserialize<'de> for TagNames {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TagsVisitor;
        impl<'de> Visitor<'de> for TagsVisitor {
            type Value = TagNames;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list of tag names")
            }
            fn visit_unit<E: Error>(self) -> Result<TagNames, E> {
                Ok(TagNames::default())
            }
            /// The default error would contain the text, which can be a tag name.
            fn visit_str<E: Error>(self, _: &str) -> Result<TagNames, E> {
                Err(E::custom("the tags of an entry are not a list"))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<TagNames, A::Error> {
                let mut names = Vec::new();
                let mut bytes = 0;
                while let Some(name) = items.next_element::<String>()? {
                    if name.trim().is_empty() {
                        continue;
                    }
                    bytes += tag_bytes(&name);
                    if bytes > MAX_TEXT_BYTES {
                        return Err(A::Error::custom(text_too_large()));
                    }
                    names.push(name);
                }
                Ok(TagNames(names))
            }
        }
        deserializer.deserialize_any(TagsVisitor)
    }
}

/// A text that a format requires but the import does not use. It keeps nothing in memory.
pub(super) struct UnusedText;

impl<'de> Deserialize<'de> for UnusedText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl Visitor<'_> for TextVisitor {
            type Value = UnusedText;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_str<E: Error>(self, _: &str) -> Result<UnusedText, E> {
                Ok(UnusedText)
            }
        }
        deserializer.deserialize_str(TextVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `{"entries": [{"title": …}]}`.
    struct Titles(Vec<usize>);

    #[derive(Deserialize)]
    struct Title {
        title: String,
    }

    impl Root for Titles {
        fn member<'de, A: MapAccess<'de>>(
            &mut self,
            key: &str,
            map: &mut A,
        ) -> Result<bool, A::Error> {
            if key != "entries" {
                return Ok(false);
            }
            let lengths = &mut self.0;
            map.next_value_seed(EntryList::new(
                &mut |item| {
                    lengths.push(item.entry.title.len());
                    Ok(())
                },
                |item: Title| {
                    let entry = crate::db::DiaryEntry {
                        title: item.title,
                        ..Default::default()
                    };
                    Some(entry.into())
                },
            ))?;
            Ok(true)
        }
    }

    fn title_lengths(json: String) -> Result<Vec<usize>, String> {
        let mut titles = Titles(Vec::new());
        read_object(ImportReader::from_bytes(json), "JSON", &mut titles)?;
        Ok(titles.0)
    }

    #[test]
    fn a_text_of_the_limit_is_read_and_a_longer_one_is_refused() {
        // Escaped quotes and backslashes do not end the text.
        let file = |length: usize| {
            let text = r#"\"\\"#.repeat(length / 4);
            format!(r#"{{"entries":[{{"title":"x"}},{{"title":"{text}"}}]}}"#)
        };
        assert_eq!(
            title_lengths(file(MAX_TEXT_BYTES)).unwrap(),
            [1, MAX_TEXT_BYTES / 2]
        );
        let error = title_lengths(file(MAX_TEXT_BYTES + 4)).unwrap_err();
        assert_eq!(error, text_too_large());
    }

    #[test]
    fn many_texts_may_be_longer_than_the_limit_together() {
        let half = "a".repeat(MAX_TEXT_BYTES / 2);
        let item = format!(r#"{{"title":"{half}"}}"#);
        let json = format!(r#"{{"entries":[{item},{item},{item}]}}"#);
        assert_eq!(title_lengths(json).unwrap(), [half.len(); 3]);
    }

    #[test]
    fn a_character_across_a_read_boundary_is_kept() {
        for padding in 65_500..65_560 {
            let title = format!("{}ü€", "a".repeat(padding));
            let json = format!(r#"{{"entries":[{{"title":"{title}"}}]}}"#);
            assert_eq!(title_lengths(json).unwrap(), [title.len()]);
        }
    }

    #[test]
    fn a_cut_file_and_text_after_the_end_are_errors() {
        for json in [
            r#"{"entries":[{"title":"a"}"#,
            r#"{"entries":[{"title":"a"}]"#,
            r#"{"entries":[{"title":"a"}]} x"#,
            r#"{"entries":[{"title":"a"}]}{}"#,
            "\u{feff}{\"entries\":[]}",
            "",
        ] {
            let error = title_lengths(json.to_string()).unwrap_err();
            assert!(error.starts_with("Failed to parse JSON: "), "{error}");
        }
    }

    fn tags(json: &str) -> Result<Vec<String>, String> {
        let tags = serde_json::from_str::<TagNames>(json);
        tags.map(|tags| tags.0).map_err(|e| e.to_string())
    }

    #[test]
    fn tags_that_are_not_a_list_are_refused_without_their_text() {
        assert_eq!(tags(r#"["a", " ", "", "b"]"#).unwrap(), ["a", "b"]);
        assert!(tags("null").unwrap().is_empty());
        let error = tags(r#""private name""#).unwrap_err();
        assert!(
            error.starts_with("the tags of an entry are not a list"),
            "{error}"
        );
        assert!(!error.contains("private"), "{error}");
        assert!(tags("[1]").is_err());
    }

    #[test]
    fn a_list_of_many_short_tags_is_refused() {
        let count = MAX_TEXT_BYTES / tag_bytes("a");
        let list = |count: usize| format!("[{}]", vec![r#""a""#; count].join(","));
        assert_eq!(tags(&list(count)).unwrap().len(), count);
        assert!(tags(&list(count + 1))
            .unwrap_err()
            .starts_with(&text_too_large()));
        // Blank names use no memory.
        assert!(tags(&list(count + 1).replace('a', " ")).unwrap().is_empty());
    }
}
