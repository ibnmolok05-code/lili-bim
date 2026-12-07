//! A `.docx` read for its text: the paragraphs and the table rows a specification is written in.
//!
//! A `.docx` is a zip holding `word/document.xml`, and this reads exactly that: no styles, no images, no headers, no
//! comments, and no attempt to lay anything out. A table row comes out as its cells joined by a tab, so the table reader
//! (`crate::table`) can see the shape a specification's assembly table has.
//!
//! A merged cell keeps the table's grid: a cell spanning columns (`w:gridSpan`) is followed by the columns it covers, so
//! every row of one table has the same number of tabs whatever its cells span, and a row that starts short
//! (`w:gridBefore`) or ends short (`w:gridAfter`) is padded to the same width. A cell merged down (`w:vMerge`) carries its
//! text on the row it starts at, and the rows it spans get that text again: a rating written once over three assemblies is
//! those three assemblies' rating, which is what the document means by one cell over three rows.
//!
//! It refuses rather than guesses: a file that is not a zip, a zip with no `word/document.xml`, an encrypted entry, a
//! zip64 archive, a compression this does not read, and anything past the caps. Checksums are not verified: this reads a
//! document, it does not vouch for it.

use std::io::Read;

/// The most a document may hold, bytes.
pub const MAX_BYTES: usize = 64 << 20;
/// The most its `document.xml` may hold, bytes.
pub const MAX_XML: usize = 32 << 20;
/// The most lines its text may hold.
pub const MAX_LINES: usize = 20_000;
/// The longest line its text may hold, in characters.
pub const MAX_LINE: usize = 4_096;

/// A document this crate refuses, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Not a zip: no end-of-central-directory record where one must be.
    NotAZip,
    /// A zip this does not read: several disks, or a shape it does not know.
    ZipShape(String),
    /// The entry is encrypted.
    Encrypted,
    /// A zip64 archive, which this does not read.
    Zip64,
    /// A compression method other than stored or deflated.
    Method(u16),
    /// A name, a size or an offset that runs past the file.
    Truncated,
    /// No `word/document.xml` in the archive: not a Word document.
    NoDocument,
    /// The document's XML could not be inflated.
    Inflate(String),
    /// A document past the caps.
    TooBig(usize),
    /// Text past the caps.
    TooLong(usize),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::NotAZip => "not_a_zip",
            Problem::ZipShape(_) => "zip_shape",
            Problem::Encrypted => "encrypted",
            Problem::Zip64 => "zip64",
            Problem::Method(_) => "method",
            Problem::Truncated => "truncated",
            Problem::NoDocument => "no_document",
            Problem::Inflate(_) => "inflate",
            Problem::TooBig(_) => "too_big",
            Problem::TooLong(_) => "too_long",
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NotAZip => write!(f, "the file is not a zip, so it is not a Word document"),
            Problem::ZipShape(s) => write!(f, "the zip is not one this reads: {s}"),
            Problem::Encrypted => write!(f, "the document is encrypted"),
            Problem::Zip64 => write!(f, "the archive is zip64, which this does not read"),
            Problem::Method(m) => write!(f, "the entry is compressed with method {m}, and this reads stored and deflated"),
            Problem::Truncated => write!(f, "the archive points past its own end"),
            Problem::NoDocument => write!(f, "the archive holds no word/document.xml, so it is not a Word document"),
            Problem::Inflate(e) => write!(f, "the document's XML does not inflate: {e}"),
            Problem::TooBig(n) => write!(f, "the document is {n} bytes, past the cap"),
            Problem::TooLong(n) => write!(f, "its text is {n} lines or a line past the cap"),
        }
    }
}

impl std::error::Error for Problem {}

/// The text of a `.docx`: its paragraphs, and its table rows with their cells joined by a tab.
pub fn text(bytes: &[u8]) -> Result<Vec<String>, Problem> {
    let xml = entry(bytes, "word/document.xml")?;
    let xml = String::from_utf8(xml).map_err(|e| Problem::Inflate(e.to_string()))?;
    lines(&xml)
}

/// The bytes of one entry of a zip.
fn entry(bytes: &[u8], want: &str) -> Result<Vec<u8>, Problem> {
    if bytes.len() > MAX_BYTES {
        return Err(Problem::TooBig(bytes.len()));
    }
    let (start, count) = directory(bytes)?;
    let mut at = start;
    for _ in 0..count {
        let (name, method, flags, size, local) = central(bytes, at)?;
        if name == want {
            if flags & 1 != 0 {
                return Err(Problem::Encrypted);
            }
            return read_entry(bytes, local, method, size);
        }
        at = skip_entry(bytes, at)?;
    }
    Err(Problem::NoDocument)
}

/// Where the central directory starts and how many entries it holds.
fn directory(b: &[u8]) -> Result<(usize, usize), Problem> {
    if b.len() < 22 {
        return Err(Problem::NotAZip);
    }
    let last = b.len() - 22;
    let first = last.saturating_sub(0xFFFF);
    let mut at = last;
    loop {
        if b[at..].starts_with(&[0x50, 0x4b, 0x05, 0x06]) {
            let count = u16le(b, at + 10)? as usize;
            let start = u32le(b, at + 16)? as usize;
            if start > b.len() {
                return Err(Problem::Truncated);
            }
            return Ok((start, count));
        }
        if at == first {
            return Err(Problem::NotAZip);
        }
        at -= 1;
    }
}

/// One central directory entry: its name, method, flags, compressed size and local header offset.
fn central(b: &[u8], at: usize) -> Result<(String, u16, u16, usize, usize), Problem> {
    if at + 46 > b.len() || !b[at..].starts_with(&[0x50, 0x4b, 0x01, 0x02]) {
        return Err(Problem::ZipShape("a central directory entry is not where it says".into()));
    }
    let flags = u16le(b, at + 8)?;
    let method = u16le(b, at + 10)?;
    let size = u32le(b, at + 20)? as usize;
    let name_len = u16le(b, at + 28)? as usize;
    let extra_len = u16le(b, at + 30)? as usize;
    let local = u32le(b, at + 42)? as usize;
    let end = at + 46 + name_len;
    if end > b.len() {
        return Err(Problem::Truncated);
    }
    let name = String::from_utf8_lossy(&b[at + 46..end]).to_string();
    if size == 0xFFFF_FFFF || local == 0xFFFF_FFFF || extra_has_zip64(&b[end..end + extra_len]) {
        return Err(Problem::Zip64);
    }
    if local >= b.len() {
        return Err(Problem::Truncated);
    }
    Ok((name, method, flags, size, local))
}

/// Where the next central directory entry starts.
fn skip_entry(b: &[u8], at: usize) -> Result<usize, Problem> {
    if at + 46 > b.len() {
        return Err(Problem::Truncated);
    }
    let name_len = u16le(b, at + 28)? as usize;
    let extra_len = u16le(b, at + 30)? as usize;
    let comment_len = u16le(b, at + 32)? as usize;
    let next = at + 46 + name_len + extra_len + comment_len;
    if next > b.len() {
        return Err(Problem::Truncated);
    }
    Ok(next)
}

/// Whether an extra field names zip64, which this does not read.
fn extra_has_zip64(extra: &[u8]) -> bool {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let id = u16::from_le_bytes([extra[at], extra[at + 1]]);
        let size = u16::from_le_bytes([extra[at + 2], extra[at + 3]]) as usize;
        if id == 0x0001 {
            return true;
        }
        at += 4 + size;
    }
    false
}

/// One entry's bytes, inflated when it is deflated.
fn read_entry(b: &[u8], local: usize, method: u16, size: usize) -> Result<Vec<u8>, Problem> {
    if local + 30 > b.len() || !b[local..].starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
        return Err(Problem::ZipShape("a local header is not where its entry says".into()));
    }
    let name_len = u16le(b, local + 26)? as usize;
    let extra_len = u16le(b, local + 28)? as usize;
    let start = local + 30 + name_len + extra_len;
    let end = start.checked_add(size).ok_or(Problem::Truncated)?;
    if end > b.len() {
        return Err(Problem::Truncated);
    }
    let raw = &b[start..end];
    match method {
        0 => Ok(raw.to_vec()),
        8 => {
            let mut out = Vec::new();
            let mut d = flate2::read::DeflateDecoder::new(raw);
            let mut buf = [0u8; 8192];
            loop {
                let n = d.read(&mut buf).map_err(|e| Problem::Inflate(e.to_string()))?;
                if n == 0 {
                    break;
                }
                if out.len() + n > MAX_XML {
                    return Err(Problem::TooBig(out.len() + n));
                }
                out.extend_from_slice(&buf[..n]);
            }
            Ok(out)
        }
        m => Err(Problem::Method(m)),
    }
}

/// A `document.xml`'s paragraphs and table rows, as text.
fn lines(xml: &str) -> Result<Vec<String>, Problem> {
    let mut out = Vec::new();
    let mut line = String::new();
    let mut in_text = false;
    let mut in_cell = false;
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    // The table being read: what each column held on the row before, which a cell merged down repeats, and which of this
    // row's columns are such a cell.
    let mut above: Vec<String> = Vec::new();
    let mut down: Vec<bool> = Vec::new();
    // The cell being read: the columns it spans, and whether it is merged down from the row above.
    let (mut span, mut merged) = (1usize, false);
    // Columns this row leaves empty before its first cell and after its last.
    let mut after = 0usize;
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        if in_text {
            let into = if in_cell { &mut cell } else { &mut line };
            push_escaped(into, before);
        }
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        match (closing, name) {
            (false, "w:t") => in_text = !tag.ends_with('/'),
            (true, "w:t") => in_text = false,
            (false, "w:tbl") => above.clear(),
            (true, "w:tbl") => {
                above.clear();
                cells.clear();
                down.clear();
            }
            (false, "w:tc") => {
                in_cell = true;
                cell.clear();
                span = 1;
                merged = false;
            }
            (true, "w:tc") => {
                in_cell = false;
                let text = cell.trim().to_string();
                cell.clear();
                // A cell merged down holds nothing of its own: the row above has its text.
                cells.push(if merged { String::new() } else { text });
                down.push(merged);
                for _ in 1..span {
                    cells.push(String::new());
                    down.push(false);
                }
                span = 1;
                merged = false;
            }
            (false, "w:gridSpan") => span = attr(tag, "w:val").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 64),
            (false, "w:vMerge") => merged = attr(tag, "w:val").is_none_or(|v| v != "restart"),
            (false, "w:gridBefore") => {
                let before = attr(tag, "w:val").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(64);
                for _ in 0..before {
                    cells.insert(0, String::new());
                    down.insert(0, false);
                }
            }
            (false, "w:gridAfter") => after = attr(tag, "w:val").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(64),
            (false, "w:tab") => {
                let into = if in_cell { &mut cell } else { &mut line };
                push_escaped(into, " ");
            }
            (false, "w:br") => {
                if in_cell {
                    cell.push(' ');
                } else {
                    take(&mut out, &mut line)?;
                }
            }
            (true, "w:p") => {
                if in_cell {
                    if !cell.is_empty() {
                        cell.push(' ');
                    }
                } else {
                    take(&mut out, &mut line)?;
                }
            }
            (true, "w:tr") if !cells.is_empty() => {
                for _ in 0..after {
                    cells.push(String::new());
                    down.push(false);
                }
                after = 0;
                // The rows a merged cell spans get its text again, column by column.
                for (index, continued) in down.iter().enumerate() {
                    if *continued
                        && cells.get(index).is_some_and(String::is_empty)
                        && let Some(text) = above.get(index)
                    {
                        cells[index] = text.clone();
                    }
                }
                out.push(cells.join("\t"));
                above = cells.clone();
                cells.clear();
                down.clear();
            }
            _ => {}
        }
    }
    take(&mut out, &mut line)?;
    Ok(out)
}

/// A tag's attribute, as `<w:gridSpan w:val="2"/>` writes one: `w:val` there gives `2`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(name)?;
    let rest = &tag[at + name.len()..];
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &rest[1..];
    let end = rest.find(quote)?;
    Some(&rest[..end])
}

/// Two little-endian bytes of a zip.
fn u16le(b: &[u8], at: usize) -> Result<u16, Problem> {
    let bytes: [u8; 2] = b.get(at..at + 2).and_then(|s| s.try_into().ok()).ok_or(Problem::Truncated)?;
    Ok(u16::from_le_bytes(bytes))
}

/// Four little-endian bytes of a zip.
fn u32le(b: &[u8], at: usize) -> Result<u32, Problem> {
    let bytes: [u8; 4] = b.get(at..at + 4).and_then(|s| s.try_into().ok()).ok_or(Problem::Truncated)?;
    Ok(u32::from_le_bytes(bytes))
}

/// A finished line, kept when it has anything in it.
fn take(out: &mut Vec<String>, line: &mut String) -> Result<(), Problem> {
    let text = line.trim().to_string();
    line.clear();
    if text.is_empty() {
        return Ok(());
    }
    if text.chars().count() > MAX_LINE {
        return Err(Problem::TooLong(text.chars().count()));
    }
    if out.len() == MAX_LINES {
        return Err(Problem::TooLong(MAX_LINES));
    }
    out.push(text);
    Ok(())
}

/// Text with XML's escapes read back.
fn push_escaped(into: &mut String, s: &str) {
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        into.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let Some(semi) = tail.find(';') else {
            into.push_str(tail);
            return;
        };
        let entity = &tail[1..semi];
        let read = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity.strip_prefix('#').and_then(|n| {
                let code = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse::<u32>().ok(), |h| u32::from_str_radix(h, 16).ok());
                code.and_then(char::from_u32)
            }),
        };
        match read {
            Some(c) => into.push(c),
            None => into.push_str(&tail[..=semi]),
        }
        rest = &tail[semi + 1..];
    }
    into.push_str(rest);
}
