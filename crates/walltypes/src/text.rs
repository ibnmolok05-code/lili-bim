//! A document's text, as the lines [`crate::table`] reads.
//!
//! A specification's text may arrive from anywhere: a `.txt` file, a Word document through [`crate::docx`], or an
//! extractor that read a PDF. This turns bytes into lines and nothing else: it keeps the tabs a table's cells are separated
//! by, drops the empty lines, and reads a byte-order mark, `\r\n` and `\r` the way the files that carry them write them.
//!
//! It refuses what it cannot read: bytes that are not UTF-8, and text past the caps. It does not guess an encoding.

use std::fmt;

/// The most text it reads, bytes.
pub const MAX_BYTES: usize = 8 << 20;
/// The most lines it returns.
pub const MAX_LINES: usize = 20_000;

/// Text this refuses, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The bytes are not UTF-8.
    NotUtf8,
    /// Text past the caps.
    TooBig(usize),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::NotUtf8 => "not_utf8",
            Problem::TooBig(_) => "too_big",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NotUtf8 => write!(f, "the text is not UTF-8"),
            Problem::TooBig(n) => write!(f, "the text is {n} bytes or lines, past the cap"),
        }
    }
}

impl std::error::Error for Problem {}

/// The lines of a document's text, its tabs kept.
pub fn lines(bytes: &[u8]) -> Result<Vec<String>, Problem> {
    if bytes.len() > MAX_BYTES {
        return Err(Problem::TooBig(bytes.len()));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| Problem::NotUtf8)?;
    let mut out = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.replace('\r', "");
        if line.trim().is_empty() {
            continue;
        }
        if out.len() == MAX_LINES {
            return Err(Problem::TooBig(MAX_LINES));
        }
        out.push(line.trim_end().to_string());
    }
    Ok(out)
}
