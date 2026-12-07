//! A document's text, as the lines [`crate::table`] reads.
//!
//! A specification's text may arrive from anywhere: a `.txt` file, a Word document through [`crate::docx`], or an
//! extractor that read a PDF. This turns bytes into lines and nothing else: it keeps the tabs a table's cells are separated
//! by, drops the empty lines, and reads a byte-order mark, `\r\n` and `\r` the way the files that carry them write them.
//!
//! An export that writes its table in columns instead of tabs (pandoc's Markdown does, and so do most text exports of a
//! table) is turned into rows of tabs: a line of dashes under the header says where the columns stand, the line above it is
//! the header, and the lines below it are cut at those places, so a cell that holds nothing stays a cell and the row keeps
//! its width. A line that starts left of the first column, or runs past the last, is not part of that table and is left as
//! it is.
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
    Ok(aligned(out))
}

/// An export's aligned table as rows of tabs, the lines around it as they are. See the module's own note.
fn aligned(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some(columns) = ruler(&lines[at]) else {
            out.push(lines[at].clone());
            at += 1;
            continue;
        };
        // The line above a ruler is the table's header, when it is one: a line already turned into a row is not.
        let header = out.last().filter(|line| !line.contains('\t')).and_then(|line| cut(line, &columns));
        if header.is_none() {
            out.push(lines[at].clone());
            at += 1;
            continue;
        }
        if let Some(header) = header {
            out.pop();
            out.push(header);
        }
        at += 1;
        while at < lines.len() {
            // A ruler of its own starts the next table: it is not a row of this one.
            if ruler(&lines[at]).is_some() {
                break;
            }
            let Some(row) = cut(&lines[at], &columns) else { break };
            out.push(row);
            at += 1;
        }
    }
    out
}

/// Where an export's aligned table puts its columns: the dashes of a ruler line, as the bytes each run covers. `None` for a
/// line that is not one, or that holds anything but dashes and the spaces between them.
fn ruler(line: &str) -> Option<Vec<(usize, usize)>> {
    let mut columns: Vec<(usize, usize)> = Vec::new();
    let mut run: Option<usize> = None;
    for (at, c) in line.char_indices() {
        if matches!(c, '-' | '=' | ':' | '+') {
            run.get_or_insert(at);
        } else if let Some(start) = run.take()
            && at - start >= 2
        {
            columns.push((start, at));
        }
    }
    if let Some(start) = run
        && line.len() - start >= 2
    {
        columns.push((start, line.len()));
    }
    if columns.len() < 2 || line.chars().any(|c| !c.is_whitespace() && !matches!(c, '-' | '=' | ':' | '+')) {
        return None;
    }
    Some(columns)
}

/// One line of an aligned table, cut at the columns and joined with tabs; `None` for a line that is not one of its rows: it
/// starts left of the first column, or runs past the last. A line that ends early ends in empty cells, which is what a row
/// whose last cells hold nothing looks like.
fn cut(line: &str, columns: &[(usize, usize)]) -> Option<String> {
    let (first, _) = *columns.first()?;
    let (_, last) = *columns.last()?;
    if line.len() < first || !line[..first].trim().is_empty() {
        return None;
    }
    if line.len() > last && !line[last..].trim().is_empty() {
        return None;
    }
    let cells: Vec<String> = columns.iter().map(|(a, b)| line.get(*a..(*b).min(line.len())).unwrap_or("").trim().to_string()).collect();
    if cells.iter().all(String::is_empty) {
        return None;
    }
    Some(cells.join("\t"))
}
