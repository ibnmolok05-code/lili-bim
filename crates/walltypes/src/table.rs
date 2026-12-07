//! A specification's assembly table, read from the text of a document into a [`Spec`].
//!
//! The table is what a specification calls its wall types: a header row naming the columns, then one row per assembly. A
//! row's cells are joined by tabs, as [`crate::docx`] hands them over. The columns are read by name, in the document's own
//! language only as far as the names below go, and a column the table does not have is a refusal, never a default.
//!
//! The layer cell is the one place with a grammar, because a person has to be able to write it and this has to read it
//! without guessing: layers separated by `;`, each `<thickness mm> <material> <function>`, the function one of
//! `structure`, `substrate`, `thermal`, `membrane` or `finish`, and the layers written from the exterior side in. Anything
//! else in that cell is refused with its line and its text. A column the header does not name (a header merged across
//! columns the rows below keep apart) may hold nothing; a value in it is refused, with its line and column.
//!
//! Two lines outside the table may set the spec's own limits, each `name: value`:
//! `min exterior thickness: 200` and `fire rating parameter: FireRating`. Absent, the spec names neither, and a wall
//! without a rating is a question rather than a pass. They are read wherever they stand, before the table or after it: a
//! line that ends the table (a second table of another shape, say) ends the rows, not the document.

use std::fmt;

use crate::spec::{Assembly, Function, Layer, MAX_TEXT, Problem as SpecProblem, Spec};

/// The longest cell this reads, in characters.
pub const MAX_CELL: usize = 4_096;
/// The most rows a table may hold.
pub const MAX_ROWS: usize = 512;

/// A table this crate refuses, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// No row names the code and layer columns, so there is no assembly table here.
    NoTable,
    /// A table without one of the columns an assembly needs.
    MissingColumn(&'static str),
    /// A row whose cell count is not the header's.
    BadRow {
        /// The line, 1-based.
        line: usize,
        /// The cells it holds.
        cells: usize,
        /// The cells the header holds.
        expected: usize,
    },
    /// A cell with text under a header cell that names no column: a header merged across columns the rows below keep
    /// apart. The document does not say what that cell is, and dropping it could drop the value that decides a wall.
    UnnamedColumn {
        /// The line, 1-based.
        line: usize,
        /// The column, 1-based.
        column: usize,
        /// The cell's text.
        cell: String,
    },
    /// A row with no code in its code cell.
    EmptyCode {
        /// The line, 1-based.
        line: usize,
    },
    /// An exterior cell that says neither exterior nor interior.
    BadExterior {
        /// The line, 1-based.
        line: usize,
        /// The cell's text.
        cell: String,
    },
    /// A number that is not one.
    BadNumber {
        /// The line, 1-based.
        line: usize,
        /// The cell's text.
        cell: String,
    },
    /// A layer cell that does not follow the grammar.
    BadLayer {
        /// The line, 1-based.
        line: usize,
        /// The cell's text.
        cell: String,
    },
    /// A cell past what a spec may hold.
    LongText {
        /// The line, 1-based.
        line: usize,
    },
    /// A table with no row under its header.
    NoRows,
    /// More rows than a table may hold.
    TooManyRows(usize),
    /// A spec that does not hold together, once the table is read.
    Spec(SpecProblem),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::NoTable => "no_table",
            Problem::MissingColumn(_) => "missing_column",
            Problem::BadRow { .. } => "bad_row",
            Problem::UnnamedColumn { .. } => "unnamed_column",
            Problem::EmptyCode { .. } => "empty_code",
            Problem::BadExterior { .. } => "bad_exterior",
            Problem::BadNumber { .. } => "bad_number",
            Problem::BadLayer { .. } => "bad_layer",
            Problem::LongText { .. } => "long_text",
            Problem::NoRows => "no_rows",
            Problem::TooManyRows(_) => "too_many_rows",
            Problem::Spec(_) => "spec",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NoTable => write!(f, "no row names the code and layer columns: this document has no assembly table"),
            Problem::MissingColumn(c) => write!(f, "the table has no {c} column"),
            Problem::BadRow { line, cells, expected } => {
                write!(f, "line {line} has {cells} cells where the header has {expected}")
            }
            Problem::UnnamedColumn { line, column, cell } => {
                write!(f, "line {line}: \"{cell}\" stands in column {column}, which the header does not name")
            }
            Problem::EmptyCode { line } => write!(f, "line {line} names no code"),
            Problem::BadExterior { line, cell } => {
                write!(f, "line {line}: \"{cell}\" says neither exterior nor interior")
            }
            Problem::BadNumber { line, cell } => write!(f, "line {line}: \"{cell}\" is not a number"),
            Problem::BadLayer { line, cell } => {
                write!(f, "line {line}: \"{cell}\" is not layers of \"<thickness> <material> <function>\" separated by ';'")
            }
            Problem::LongText { line } => write!(f, "line {line} holds a cell longer than a spec may"),
            Problem::NoRows => write!(f, "the table has no assembly under its header"),
            Problem::TooManyRows(n) => write!(f, "the table has more than {n} rows"),
            Problem::Spec(p) => write!(f, "the assemblies do not make a spec: {p}"),
        }
    }
}

impl std::error::Error for Problem {}

/// The columns a table may hold, as the names it may call them.
const COLUMNS: &[(&str, &[&str])] = &[
    ("code", &["code", "mark", "type", "type code", "assembly", "assembly code"]),
    ("name", &["name", "description", "title", "assembly name"]),
    ("source", &["source", "reference", "ref", "clause", "section", "where from"]),
    ("exterior", &["exterior", "external", "side", "walls", "where"]),
    ("fire", &["fire", "fire rating", "rating", "fire resistance", "fr", "resistance"]),
    ("spaces", &["space", "spaces", "use", "uses", "room", "rooms"]),
    ("thickness", &["thickness", "total thickness", "mm", "thickness mm"]),
    ("layers", &["layers", "layer", "composition", "build up", "build-up", "construction", "make up", "make-up"]),
];

/// A header cell's column, if it names one.
fn column(cell: &str) -> Option<&'static str> {
    let name = cell.trim().to_lowercase().replace(['_', '-'], " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    COLUMNS.iter().find(|(_, names)| names.contains(&name.as_str())).map(|(c, _)| *c)
}

/// The columns of one header line, by position: a row that names the code column is the table's header.
fn header(cells: &[String]) -> Option<Vec<&'static str>> {
    let columns: Vec<Option<&'static str>> = cells.iter().map(|c| column(c)).collect();
    if !columns.contains(&Some("code")) {
        return None;
    }
    Some(columns.into_iter().map(|c| c.unwrap_or("")).collect())
}

/// A spec read from a document's lines: its assembly table, and the limits the lines outside it name.
pub fn read(lines: &[String]) -> Result<Spec, Problem> {
    let mut min_exterior_thickness_mm = None;
    let mut fire_rating_parameter = None;
    let mut table: Option<(usize, Vec<&'static str>)> = None;
    let mut assemblies: Vec<Assembly> = Vec::new();
    // A line that ends the table, once its rows have started: the table is read, and the lines after it are still read for
    // the limits a specification names there.
    let mut closed = false;
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        let cells: Vec<String> = line.split('\t').map(|c| c.trim().to_string()).collect();
        if cells.len() == 1 {
            if let Some((name, value)) = line.split_once(':') {
                let name = name.trim().to_lowercase();
                let value = value.trim();
                if name == "min exterior thickness" || name == "minimum exterior thickness" {
                    min_exterior_thickness_mm = Some(number_of(number, value)?);
                } else if name == "fire rating parameter" && !value.is_empty() {
                    fire_rating_parameter = Some(text(number, value)?);
                }
            }
            continue;
        }
        if closed {
            continue;
        }
        match &table {
            None => {
                if let Some(columns) = header(&cells) {
                    if !columns.contains(&"layers") {
                        return Err(Problem::MissingColumn("layers"));
                    }
                    table = Some((cells.len(), columns));
                }
            }
            Some((expected, columns)) => {
                if cells.len() != *expected {
                    if assemblies.is_empty() {
                        return Err(Problem::BadRow { line: number, cells: cells.len(), expected: *expected });
                    }
                    closed = true;
                    continue;
                }
                // A column the header does not name may hold nothing, as a merged header's spare column does; a value in it
                // is a cell this cannot place, and guessing where it belongs is what this reader does not do.
                let unnamed = columns.iter().enumerate().find(|(i, c)| c.is_empty() && cells.get(*i).is_some_and(|v| !v.trim().is_empty()));
                if let Some((index, _)) = unnamed {
                    return Err(Problem::UnnamedColumn { line: number, column: index + 1, cell: cells[index].trim().to_string() });
                }
                if assemblies.len() == MAX_ROWS {
                    return Err(Problem::TooManyRows(MAX_ROWS));
                }
                assemblies.push(row(number, &cells, columns)?);
            }
        }
    }
    if table.is_none() {
        return Err(Problem::NoTable);
    }
    if assemblies.is_empty() {
        return Err(Problem::NoRows);
    }
    let spec = Spec { assemblies, fire_rating_parameter, min_exterior_thickness_mm };
    spec.check().map_err(Problem::Spec)?;
    Ok(spec)
}

/// One table row as an assembly.
fn row(number: usize, cells: &[String], columns: &[&'static str]) -> Result<Assembly, Problem> {
    let mut code = String::new();
    let mut name = String::new();
    let mut source = None;
    let mut exterior = None;
    let mut fire_rating = None;
    let mut spaces: Vec<String> = Vec::new();
    let mut thickness_mm = None;
    let mut layers: Vec<Layer> = Vec::new();
    for (cell, column) in cells.iter().zip(columns) {
        match *column {
            "code" => code = text(number, cell)?,
            "name" => name = text(number, cell)?,
            "source" => {
                if !cell.trim().is_empty() {
                    source = Some(text(number, cell)?);
                }
            }
            "exterior" => exterior = exterior_of(number, cell)?,
            "fire" => {
                let rating = cell.trim();
                if !rating.is_empty() && rating != "-" && !rating.eq_ignore_ascii_case("none") && !rating.eq_ignore_ascii_case("n/a") {
                    fire_rating = Some(text(number, rating)?);
                }
            }
            "spaces" => {
                spaces = cell
                    .split([',', ';'])
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| text(number, s))
                    .collect::<Result<Vec<_>, _>>()?
            }
            "thickness" => {
                if !cell.trim().is_empty() {
                    thickness_mm = Some(number_of(number, cell)?);
                }
            }
            "layers" => layers = layers_of(number, cell)?,
            _ => {}
        }
    }
    if code.is_empty() {
        return Err(Problem::EmptyCode { line: number });
    }
    Ok(Assembly { code, name, source, exterior, fire_rating, spaces, layers, thickness_mm })
}

/// An exterior cell: `Some(true)`, `Some(false)`, or neither.
fn exterior_of(number: usize, cell: &str) -> Result<Option<bool>, Problem> {
    let cell = cell.trim().to_lowercase();
    match cell.as_str() {
        "" | "-" | "any" | "either" | "both" => Ok(None),
        "exterior" | "external" | "ext" | "outside" | "e" => Ok(Some(true)),
        "interior" | "internal" | "int" | "inside" | "i" => Ok(Some(false)),
        _ => Err(Problem::BadExterior { line: number, cell: cell.to_string() }),
    }
}

/// A layer cell: `<thickness> <material> <function>` per layer, layers separated by `;`.
fn layers_of(number: usize, cell: &str) -> Result<Vec<Layer>, Problem> {
    let mut layers = Vec::new();
    for part in cell.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut words = part.split_whitespace();
        let Some(thickness) = words.next() else {
            return Err(Problem::BadLayer { line: number, cell: cell.to_string() });
        };
        let Ok(thickness_mm) = thickness.parse::<f64>() else {
            return Err(Problem::BadLayer { line: number, cell: cell.to_string() });
        };
        let words: Vec<&str> = words.collect();
        let Some((function, material)) = words.split_last() else {
            return Err(Problem::BadLayer { line: number, cell: cell.to_string() });
        };
        let function = match function.to_lowercase().as_str() {
            "structure" => Function::Structure,
            "substrate" => Function::Substrate,
            "thermal" => Function::Thermal,
            "membrane" => Function::Membrane,
            "finish" => Function::Finish,
            _ => return Err(Problem::BadLayer { line: number, cell: cell.to_string() }),
        };
        let material = material.join(" ");
        if material.is_empty() {
            return Err(Problem::BadLayer { line: number, cell: cell.to_string() });
        }
        layers.push(Layer { function, material, thickness_mm });
    }
    if layers.is_empty() {
        return Err(Problem::BadLayer { line: number, cell: cell.to_string() });
    }
    Ok(layers)
}

/// A cell's number.
fn number_of(number: usize, cell: &str) -> Result<f64, Problem> {
    let cell = cell.trim().trim_end_matches("mm").trim();
    cell.parse::<f64>().map_err(|_| Problem::BadNumber { line: number, cell: cell.to_string() })
}

/// A cell's text, refused when it is past what a spec may hold.
fn text(number: usize, cell: &str) -> Result<String, Problem> {
    let cell = cell.trim().to_string();
    if cell.chars().count() > MAX_TEXT || cell.chars().count() > MAX_CELL {
        return Err(Problem::LongText { line: number });
    }
    Ok(cell)
}
