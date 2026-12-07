//! A specification document, read into a [`Spec`] from the file it arrives as.
//!
//! Three kinds are read: a Word document (`.docx`), through [`crate::docx`], which keeps a table's rows and their cells; and
//! plain text (`.txt`, `.md`), through [`crate::text`], where a table's cells are separated by tabs. Both go to
//! [`crate::table`], which reads the assembly table out of the lines.
//!
//! A PDF is not read. This says so rather than failing quietly: a specification that arrives as a PDF is refused with
//! [`Problem::PdfNotRead`], and the app tells the person to hand over the Word document or a text export instead. Reading a
//! PDF's table needs its words' positions clustered into columns, which no reader here has.
//!
//! The kind is taken from the file's name, which the app has and the bytes do not. Nothing is guessed from the content: a
//! file named `.docx` that is not one is refused by the Word reader, not read as text.

use std::fmt;

use crate::docx;
use crate::spec::{Problem as SpecProblem, Spec};
use crate::table;
use crate::text;

/// A document this refuses, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// A PDF: not read yet.
    PdfNotRead,
    /// A name this does not know how to read.
    UnknownKind(String),
    /// A Word document this does not read.
    Docx(docx::Problem),
    /// Text this does not read.
    Text(text::Problem),
    /// Lines with no table it can read, or a table that does not make a spec.
    Table(table::Problem),
    /// A spec that does not hold together, once the table is read.
    Spec(SpecProblem),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::PdfNotRead => "pdf_not_read",
            Problem::UnknownKind(_) => "unknown_kind",
            Problem::Docx(p) => p.code(),
            Problem::Text(p) => p.code(),
            Problem::Table(p) => p.code(),
            Problem::Spec(p) => p.code(),
        }
    }

    /// What the person who handed over the document should be told, in English: the app translates the code, and shows
    /// this when it has no translation of its own.
    pub fn advice(&self) -> &'static str {
        match self {
            Problem::PdfNotRead => {
                "A PDF is not read yet. Hand over the Word document, or a text or Markdown export whose table is tab-separated or aligned in columns under a line of dashes (pandoc's Markdown writes one), and the table is read from that."
            }
            Problem::UnknownKind(_) => "Only a Word document, text or Markdown can be read.",
            _ => "",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::PdfNotRead => write!(f, "the specification is a PDF, and a PDF is not read yet"),
            Problem::UnknownKind(name) => write!(f, "\"{name}\" is not a Word document, text or Markdown"),
            Problem::Docx(p) => write!(f, "{p}"),
            Problem::Text(p) => write!(f, "{p}"),
            Problem::Table(p) => write!(f, "{p}"),
            Problem::Spec(p) => write!(f, "{p}"),
        }
    }
}

impl std::error::Error for Problem {}

/// The kind of document a name says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A Word document.
    Word,
    /// Plain text, or Markdown.
    Text,
    /// A PDF, which is not read.
    Pdf,
}

/// The kind a file's name says, from its extension.
pub fn kind_of(name: &str) -> Option<Kind> {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_lowercase())?;
    match extension.as_str() {
        "docx" => Some(Kind::Word),
        "txt" | "md" | "markdown" => Some(Kind::Text),
        "pdf" => Some(Kind::Pdf),
        _ => None,
    }
}

/// A specification read from a document's bytes, by the kind its name says it is.
pub fn spec(bytes: &[u8], name: &str) -> Result<Spec, Problem> {
    match kind_of(name) {
        Some(Kind::Word) => spec_of_lines(docx::text(bytes).map_err(Problem::Docx)?),
        Some(Kind::Text) => spec_of_lines(text::lines(bytes).map_err(Problem::Text)?),
        Some(Kind::Pdf) => Err(Problem::PdfNotRead),
        None => Err(Problem::UnknownKind(name.to_string())),
    }
}

/// A specification read from the lines a reader gave.
fn spec_of_lines(lines: Vec<String>) -> Result<Spec, Problem> {
    table::read(&lines).map_err(Problem::Table)
}
