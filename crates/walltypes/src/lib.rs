//! Wall types assigned from a project specification, as a plan a person reviews.
//!
//! What this crate is: given a project's specification ([`Spec`]) and a snapshot of a model's walls and rooms
//! ([`Snapshot`]), it decides the assembly every wall should be and returns a [`Plan`]. The plan names each wall, the
//! assembly it would take and the evidence that decided it, or the question it raises instead of guessing.
//!
//! What this crate is not: it cannot change a model. There is no session, no command and no writer here, and nothing
//! touches the file a project is saved in. Applying a plan is the app's work, one approved wall at a time, and that code
//! lives outside this crate on purpose.
//!
//! It is deterministic: the same spec and the same snapshot give the same plan, entry for entry, ordered by wall id. It
//! reaches no network and opens no file: a document's bytes are handed to [`docx::text`]. Its only dependencies are serde
//! and flate2, which inflates a Word document's part.
//!
//! What fills a snapshot is the app's work, and `SNAPSHOT-CONTRACT.md` is the contract for it: every field, where it comes
//! from in the model, its unit, and what to do when it is missing.
//!
//! A snapshot says which room is on each side of each wall; [`geometry`] works that out from where the walls and the rooms
//! are, for a model that does not keep room bounding, and refuses a wall of no length, a ring of no area, or a side two
//! rooms share.
//!
//! A specification arrives as a document, not as JSON. [`docx`] reads a Word document's text, its paragraphs and its table
//! rows, and [`table`] reads an assembly table from that text into a [`Spec`]; both refuse rather than guess, naming the
//! line and the cell they could not read. [`text`] turns a document's plain text into the same lines, for text that comes
//! from anywhere else.
//!
//! Still owed: a PDF. This reads none, and Bunyan's PDF reader rebuilds a line by joining its words with spaces, so a
//! table's cell boundaries are gone before [`table`] could see them: reading a PDF's assembly table needs the word boxes
//! clustered into columns, which is new work in neither repository. Also owed: the extraction of a specification whose table
//! does not follow [`table`]'s grammar.
//!
//! The core's building codes carry a fire category with no architectural data behind it yet: `crates/core/src/codes.rs`
//! names fire resistance by element, compartments and separation, and no section in
//! `crates/core/data/codes/architectural/` holds one. When someone fills it, this crate is its consumer: an assembly's
//! rating is what such a section asks for, and the parameter the spec names is where a wall carries it.
//!
//! Everything it reports is a code: [`Reason`] for a question, [`Criterion`] for what decided an assignment, and
//! [`spec::Problem`] or [`snapshot::Problem`] for a spec or a snapshot it refuses. The app renders them in the project's
//! language. The only English text here is those problems' own, because an agent reads it.

#![deny(missing_docs)]

mod assign;
mod card;
mod plan;
mod snapshot;
mod spec;

pub mod document;
pub mod docx;
pub mod geometry;
pub mod table;
pub mod text;

#[cfg(test)]
mod card_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod docx_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod snapshot_tests;
#[cfg(test)]
mod spec_source_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod text_tests;

pub use assign::plan;
pub use card::{Card, Group, GroupKey, Row, Summary};
pub use plan::{Assignment, Criterion, Entry, Evidence, Plan, Question, Reason, RoomRef, Totals};
pub use snapshot::{Room, RoomId, Snapshot, Wall, WallId};
pub use spec::{Assembly, Function, Layer, Spec};
