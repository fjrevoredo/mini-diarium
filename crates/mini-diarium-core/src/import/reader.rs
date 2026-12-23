//! The file of an import, read in parts.

use crate::job::{JobControl, ERR_CANCELLED};
use log::error;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::sync::Arc;

/// The largest file for an importer that needs the complete text at once.
pub(crate) const MAX_WHOLE_TEXT_BYTES: u64 = 100 * 1024 * 1024;

/// The longest line for [`ImportReader::read_line`]: a line with the largest picture as Base64.
/// Tests use a small limit, because reading the real one takes long in a debug build.
pub(crate) const MAX_LINE_BYTES: u64 = if cfg!(test) {
    256 * 1024
} else {
    32 * 1024 * 1024
};

/// The largest part for [`ImportReader::read_chars`], at most 32 MiB of UTF-8.
pub(crate) const MAX_READ_CHARS: usize = 8_000_000;

const BUFFER_BYTES: usize = 64 * 1024;

/// Counts what it reads, and fails after a cancel.
struct Counted {
    source: Box<dyn Read + Send + Sync>,
    job: Arc<JobControl>,
}

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.job
            .check()
            .map_err(|_| io::Error::other(ERR_CANCELLED))?;
        let count = self.source.read(buf)?;
        self.job.add_bytes_read(count as u64);
        Ok(count)
    }
}

pub struct ImportReader {
    inner: BufReader<Counted>,
    size: u64,
}

impl ImportReader {
    pub fn open(path: &Path, job: Arc<JobControl>) -> Result<Self, String> {
        let open = || {
            let file = std::fs::File::open(path)?;
            let metadata = file.metadata()?;
            // Opening a directory works on Unix, and reading it then fails.
            if metadata.is_dir() {
                return Err(io::Error::from(io::ErrorKind::IsADirectory));
            }
            Ok((file, metadata.len()))
        };
        let (file, size) = open().map_err(|e| {
            let err = format!("Cannot access file: {}", e);
            error!("{}", err);
            err
        })?;
        Ok(Self::new(file, size, job))
    }

    fn new(source: impl Read + Send + Sync + 'static, size: u64, job: Arc<JobControl>) -> Self {
        job.set_bytes_total(size);
        let source = Counted {
            source: Box::new(source),
            job,
        };
        Self {
            inner: BufReader::with_capacity(BUFFER_BYTES, source),
            size,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        let bytes = bytes.into();
        let size = bytes.len() as u64;
        Self::new(io::Cursor::new(bytes), size, Arc::default())
    }

    /// Reads the complete file, up to [`MAX_WHOLE_TEXT_BYTES`].
    pub(crate) fn read_whole_text(mut self) -> Result<String, String> {
        let too_large = |size: u64| {
            format!(
                "File is too large ({} MB). Maximum supported size is 100 MB.",
                size / 1_048_576
            )
        };
        if self.size > MAX_WHOLE_TEXT_BYTES {
            return Err(too_large(self.size));
        }
        // The file can grow after the size check, so the read has a limit also.
        let mut text = String::with_capacity(self.size as usize);
        (&mut self.inner)
            .take(MAX_WHOLE_TEXT_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(read_error)?;
        if text.len() as u64 > MAX_WHOLE_TEXT_BYTES {
            return Err(too_large(text.len() as u64));
        }
        Ok(text)
    }

    /// The next line without its line end, or `None` at the end of the file.
    pub(crate) fn read_line(&mut self) -> Result<Option<String>, String> {
        let mut line = Vec::new();
        (&mut self.inner)
            .take(MAX_LINE_BYTES + 2)
            .read_until(b'\n', &mut line)
            .map_err(read_error)?;
        if line.is_empty() {
            return Ok(None);
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        if line.len() as u64 > MAX_LINE_BYTES {
            return Err(format!(
                "A line in the file is too long. Maximum supported size is {} MB. Nothing was \
                 imported.",
                MAX_LINE_BYTES / 1_048_576
            ));
        }
        utf8(line).map(Some)
    }

    /// The next `count` characters, or fewer at the end of the file, or `None` after it.
    ///
    /// `count` must be at least 1 and at most [`MAX_READ_CHARS`].
    pub(crate) fn read_chars(&mut self, count: usize) -> Result<Option<String>, String> {
        let mut bytes = Vec::new();
        let mut started = 0;
        loop {
            let part = self.inner.fill_buf().map_err(read_error)?;
            if part.is_empty() {
                break;
            }
            // The first byte that starts one character more than needed. Until that byte, a
            // character can continue in the next part.
            let end = part.iter().position(|byte| {
                started += usize::from(byte & 0xC0 != 0x80);
                started > count
            });
            let taken = end.unwrap_or(part.len());
            bytes.extend_from_slice(&part[..taken]);
            self.inner.consume(taken);
            // More than 4 bytes for each character are not UTF-8, so `utf8` refuses them.
            if end.is_some() || bytes.len() > 4 * count {
                break;
            }
        }
        if bytes.is_empty() {
            return Ok(None);
        }
        utf8(bytes).map(Some)
    }
}

pub(super) fn utf8(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| {
        "The file is not a UTF-8 text. Save it as UTF-8 and try again. Nothing was imported."
            .to_string()
    })
}

pub(crate) fn read_error(error: io::Error) -> String {
    format!("Failed to read file: {}", error)
}

impl Read for ImportReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl BufRead for ImportReader {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.inner.consume(amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom, Write};

    fn file_of(size: u64) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        // Sparse: the part before the last byte reads as zeros, which are valid UTF-8.
        file.seek(SeekFrom::Start(size - 1)).unwrap();
        file.write_all(b"\n").unwrap();
        file
    }

    fn read(file: &tempfile::NamedTempFile) -> Result<String, String> {
        ImportReader::open(file.path(), Arc::default())?.read_whole_text()
    }

    #[test]
    fn a_whole_text_of_the_limit_is_read() {
        let text = read(&file_of(MAX_WHOLE_TEXT_BYTES)).unwrap();
        assert_eq!(text.len() as u64, MAX_WHOLE_TEXT_BYTES);
    }

    #[test]
    fn a_whole_text_over_the_limit_is_refused() {
        let error = read(&file_of(MAX_WHOLE_TEXT_BYTES + 1)).unwrap_err();
        assert!(error.starts_with("File is too large (100 MB)"), "{error}");
    }

    #[test]
    fn a_missing_file_and_a_folder_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        for path in [dir.path().join("missing"), dir.path().to_owned()] {
            assert!(ImportReader::open(&path, Arc::default()).is_err());
        }
    }

    #[test]
    fn lines_come_without_their_line_end() {
        let mut reader = ImportReader::from_bytes("a\r\n\n\u{e9}\rb\nlast");
        let mut lines = Vec::new();
        while let Some(line) = reader.read_line().unwrap() {
            lines.push(line);
        }
        assert_eq!(lines, ["a", "", "\u{e9}\rb", "last"]);
        assert_eq!(reader.read_line().unwrap(), None);
    }

    #[test]
    fn a_line_over_the_limit_is_refused_before_it_is_read() {
        let longest = "a".repeat(MAX_LINE_BYTES as usize);
        for end in ["", "\n", "\r\n"] {
            let mut reader = ImportReader::from_bytes(format!("{longest}{end}"));
            assert_eq!(reader.read_line().unwrap().unwrap().len(), longest.len());
            let mut reader = ImportReader::from_bytes(format!("{longest}a{end}"));
            assert!(reader.read_line().unwrap_err().contains("too long"));
        }
        let job = Arc::new(JobControl::default());
        let mut endless = ImportReader::new(io::repeat(b'a'), 0, job.clone());
        assert!(endless.read_line().unwrap_err().contains("too long"));
        assert!(job.progress().bytes_read <= MAX_LINE_BYTES + 2 * BUFFER_BYTES as u64);
    }

    #[test]
    fn parts_count_characters_and_never_cut_one() {
        // Characters of 1 to 4 bytes, long enough to cross the buffer at each offset.
        let text = "a\u{e9}\u{20ac}\u{1f600}".repeat(20_000);
        for count in [1, 2, 3, 7, 50_001, 80_000, MAX_READ_CHARS] {
            let mut reader = ImportReader::from_bytes(text.as_str());
            let mut whole = String::new();
            while let Some(part) = reader.read_chars(count).unwrap() {
                whole.push_str(&part);
                let expected = whole.len() == text.len() || part.chars().count() == count;
                assert!(expected, "{count}");
                if count < 50 && whole.len() > 3 * BUFFER_BYTES {
                    break;
                }
            }
            assert!(text.starts_with(&whole), "{count}");
        }
    }

    #[test]
    fn a_text_that_is_not_utf8_is_refused() {
        let continuation = vec![0x80; 100_000];
        for bytes in [&b"ab\xff"[..], b"ab\xe2\x82", b"\xff\xfea\0", &continuation] {
            let error = ImportReader::from_bytes(bytes).read_line().unwrap_err();
            assert!(error.contains("not a UTF-8 text"), "{error}");
            let error = ImportReader::from_bytes(bytes).read_chars(10).unwrap_err();
            assert!(error.contains("not a UTF-8 text"), "{error}");
        }
    }

    #[test]
    fn reading_counts_bytes_and_stops_after_a_cancel() {
        let job = Arc::new(JobControl::default());
        let size = 3 * BUFFER_BYTES;
        let mut reader = ImportReader::new(io::repeat(b'a').take(size as u64), 7, job.clone());
        reader.fill_buf().unwrap();
        assert_eq!(job.progress().bytes_read, BUFFER_BYTES as u64);
        assert_eq!(job.progress().bytes_total, 7);
        job.cancel();
        assert!(reader.read_to_end(&mut Vec::new()).is_err());
        assert_eq!(job.progress().bytes_read, BUFFER_BYTES as u64);
    }
}
