# Wall types: the crate's notes

Wall types assigned from a project specification, as a plan a person reviews. This file says where the crate's edge is,
what it refuses and why, what the app owes it, and what is not built.

## The edge

In: a typed spec (`Spec`) and a snapshot of the model's walls and rooms (`Snapshot`). Out: a `Plan`, one entry per wall,
ordered by wall id.

Nothing here changes a model: no session, no command, no writer, no file. Applying a plan is the app's work, one `type`
command per wall a person approved (`crates/core/src/commands.rs`, the `type` command, which takes a wall's `layers` as
`[{function, material, thickness}]` and changes the type everywhere it is used). The crate cannot be given that power by
accident, and it should not be.

The snapshot is plain data for the same reason: the core has no "the rooms one wall bounds" lookup (a room is a point
whose boundary is found from the walls around it, `Model::room_bound`), so whoever fills the snapshot computes the room on
each side of each wall. A wall's left side is its exterior side, as the model's own walls have it.

## What it refuses, and why

Written as tests before the code (`src/plan_tests.rs`):

- A wall whose type the project does not have: a question, because the wall was made by something this plan cannot see.
- A wall with no room on either side: a question, because nothing says what it is.
- An exterior wall thinner than the spec's `min_exterior_thickness_mm`: a question, named by id. Thirteen thin exterior
  walls are thirteen questions, not thirteen guesses. This is the case the competitor's demo shows and the one to judge
  the feature by.
- A wall whose assembly the spec rates and which carries no rating: a question, never a silent pass.
- No assembly fits: a question. More than one fits equally: a question, with the candidates.
- A spec that does not hold together: refused whole. Two assemblies of one code, an assembly with no code, no layer, no
  structure layer, a layer of nothing, layers that do not sum to the declared thickness, a rating with no letters or
  digits, an assembly that names no criterion at all (it would swallow every wall and hide the ones that fit none).
- A snapshot naming a room it does not hold, or two walls or rooms of one id: refused whole.

A criterion the spec states beats one it leaves silent: an assembly that names the wall's space, or its rating, wins over
one that names neither. Two that state the same thing equally are a question.

## The evidence

Every assignment carries the rooms on its two sides, their names, numbers and uses, and the criteria that decided it
(`Criterion::Exterior`, `Interior`, `FireRating`, `Space`). A person reviewing the plan has to see why this wall got that
assembly; that is also what makes a question useful.

## What the app owes this crate

- What a person can hand over today: `document::spec` takes a file's bytes and its name and reads a `.docx`, a `.txt` or a
  `.md`. A `.pdf` is refused with `pdf_not_read` and advice to hand over the Word document or a text export; the card's
  `refusal` draws that where the file was chosen.
- The PDF: `docx` reads a Word document, `text` reads plain text, and `table` reads the assembly table out of either. A PDF
  has no reader here. Bunyan's PDF reader (`src/Core/Extraction/DocumentReader.cs`, `PageText`) rebuilds each line from the
  words' bounding boxes with PdfPig and joins the words of a line with single spaces: right for prose, and it loses what a
  table needs, because a row's cells come out as one line of words with no boundary between them. So handing Bunyan's text
  to `table::read` cannot read a PDF's assembly table. To do it, the extractor has to keep the word boxes it already has and
  cluster them into columns; that is new work, and it is in neither Bunyan nor this crate.
- The specification whose table is not the one `table` reads: the columns by name, the layers written
  `<thickness> <material> <function>` separated by `;`. Anything else is refused with its line and its cell, which is the
  right answer for a machine and the wrong one for a person holding a real document. Reading those is the extraction work
  Bunyan has, with a person approving what it proposes.
- The snapshot: for each wall, the room on each side, its type name, thickness, level, room bounding, and the fire rating
  read from the parameter the spec names; and the project's wall type names. `SNAPSHOT-CONTRACT.md` is the contract for it,
  field by field, with where each value comes from in the model, its unit, and what to do when it is missing.
- The apply step: the `modify` command, one wall at a time, for the walls a person approved, and nothing else: `modify`
  takes the wall's new type by name, which is the assembly's code. It is written now, in `crates/ui-egui/src/walltypes.rs`.

## The rooms on both sides

A snapshot says which room is on each side of each wall, and the app fills that from the model when the model keeps room
bounding. `geometry` works it out from the plan instead: a room is on a side of a wall when the room's boundary has an edge
along the wall, on that side, overlapping it for more than the tolerance. Left and right follow the wall's own direction,
from its first point to its second, and do not depend on the order the rooms are given in or the direction their rings are
written in. It refuses a wall of no length, a ring of fewer than three points or of no area, and a side that two rooms
share, rather than choosing. A wall whose sides the app could not work out is handed with `sides_known: false` and the plan
asks about it (`sides_unknown`) instead of dropping it: every wall the model has appears in the plan.

Not connected yet: nothing turns a project's walls and room boundaries into `Segment`s and `Ring`s, and no test here runs
it against a real project's geometry, only against squares written by hand.

## The example spec, and where each rule comes from

`specs/site-supervision.txt` is a spec this crate reads, and `SPEC-SOURCES.md` says where every assembly in it comes from:
the Site Supervision handbook's §12.4, Table 12.1, page 408, which reproduces ACI 216.1-97's minimum equivalent thickness
for singular-layer concrete walls by aggregate type and fire rating: all four of its rows, twenty assemblies. An assembly now carries a `source`, read from a
`Source` column, so the citation travels with it into the plan. Two rules the book gives are deliberately not encoded, and
`SPEC-SOURCES.md` says why for each: §3.3.6's protection of a membrane names no criterion and would fit every wall, and
§3.3.1's 4 to 5 mm membrane is a range, not a number a wall can be held to. Interior partitions are not in the book at all,
so no interior assembly is invented.

## Thickness as a criterion

A spec can give several assemblies the same exterior, rating and spaces, which the table above does: four aggregates at
every rating. The plan narrows those by the wall's own thickness, and assigns only when exactly one of them is that thick
(`Criterion::Thickness` in the evidence); when none is, or several are, it asks. That keeps a table keyed by thickness
useful without letting the nearest row stand in for the right one.

## The fire rating

The model has no fire rating field and this crate does not add one: the project file format stays as it is. A rating is a
project parameter on walls, and the spec names the parameter (`fire_rating_parameter`). The core's building codes have a
fire category with no architectural data behind it yet; when it is filled, an assembly's rating is what that section
would ask for, and this crate is its consumer.

## A wall as several segments, and a room with no boundary

`geometry::sides` takes a wall's segments as a list and gathers their rooms per wall, so a curved wall arrives as the chords
`bimcraft_core::walls::centre_line` gives it and its sides are the sides of those chords; chords that name different rooms
on one side are a refusal (`two_rooms`), not a choice. `geometry::unreadable_rings` names a room whose ring is too short or
encloses nothing instead of refusing the whole level, and `geometry::could_change` says which walls a missing room could
still change: the ones with a side no room was found on. A wall with a room on both sides is known either way.

## A real Word document: merged cells

`docx` keeps a table's grid when cells are merged. A cell spanning columns (`w:gridSpan`) is followed by the columns it
covers, and a row that starts short (`w:gridBefore`) or ends short (`w:gridAfter`) is padded, so every row of a table has the
same number of tabs whatever its cells span. A cell merged down (`w:vMerge`) carries its text on the row it starts at and
the rows it spans get that text again: a fire rating written once over three assemblies is those three assemblies' rating,
which is what one cell over three rows means. `tests/fixtures/merged.docx` is that document, written by
`tests/fixtures/make.py`, and the reader's tests read it and the specification it makes.
`tests/fixtures/word-spec.docx` is written by `tests/fixtures/make_real.py` with python-docx, a library that writes what
Word writes: a specification whose fire rating is one cell over two walls. Reading it found a real fault and fixed it: a
line that ended the table (a second table of another shape) ended the reading too, so the limits a specification names
below its tables were lost. The rows end, the document does not.

## Two rooms on one side of a wall

`geometry::read` returns what it read and, separately, the walls with two rooms on a side, with both rooms. The snapshot
carries them in `sides_disputed`, and the plan asks about that wall with `two_rooms`, naming both in `Question::disputed`;
the card shows them where it shows the rooms. The wall is not assigned and not dropped. `geometry::sides` still refuses the
whole reading for a caller that would rather stop, which is what its tests have always said.

## A header merged across columns the rows keep apart

A specification's header may merge one cell over two columns the rows below split. `docx` keeps the grid, so the header
names the first and leaves the second unnamed; a value in an unnamed column is refused (`unnamed_column`) because the
document does not say what it is and dropping it could drop the value that decides a wall. An unnamed column that holds
nothing costs nothing, which is the common case: `tests/fixtures/word-merged-header.docx`, written with python-docx, is
that table, and it reads as two assemblies.

## An export that writes its table in columns

The refusal for a PDF tells a person to hand over the Word document or a text or Markdown export. That advice was wrong
until it was tried: pandoc's Markdown export writes the table aligned in columns under a line of dashes, not separated by
tabs, and LibreOffice's text export writes one cell per line, which nothing can put back together. `text` now turns the
first into rows of tabs: the dashes say where the columns stand, the line above them is the header, and the lines below are
cut there, so a cell that holds nothing stays a cell and a row keeps its width. A line that starts left of the first column
is not part of the table and is left alone. `tests/fixtures/word-spec.md` is pandoc's export of `word-spec.docx`, and it
reads as the same three assemblies. LibreOffice's text export is still not read, and the advice now says what does work.

## The card, checked without the app

`bimcraft-core` cannot be built on the machine this was written on: its `rustc` is killed with SIGKILL at about 1.8 GB, so
`cargo check -p bimcraft-ui-egui` never reaches the card. The card is checked instead by a stand-alone crate outside this
repository that depends on `egui 0.36` and on `bimcraft-walltypes` by path, includes `crates/ui-egui/src/walltypes_card.rs`
through `#[path]`, and stands in for the app's `lang` (`t` and `tf`, English in, English out). There the card compiles,
`cargo clippy --all-targets -- -D warnings` is clean, and a test draws three real frames of a two-assembly house and checks
that the card asks for nothing until a person presses something. That proves the file compiles and draws. It does not prove
it compiles inside `bimcraft-ui-egui`, and no screen has shown it.

## The app: Manage > Wall Types

`crates/ui-egui/src/walltypes.rs` is the wiring: a ribbon button, a file dialog for the specification, the snapshot read
from the open project, the card, and the `modify` command for each wall a person ticked. It is **written, never compiled**,
like the card inside the app: nothing in `crates/ui-egui` builds on the machine this was written on. `BUILD-WINDOWS.md`
says what to run on a Windows machine and what to look at, and `build.cmd` at the repository's root runs it.

What the wiring decides, so it can be checked by reading it:

- A wall's id in the snapshot is the model's own element id, so a ticked list names walls the project still has; a wall that
  has left the project is counted and not touched, and the person is told.
- The sides are worked out a level at a time, because `geometry::sides` compares one flat plan and a project is not flat.
- A level whose rooms have no boundary, a curved wall, and a refusal from `geometry::sides` leave their walls with
  `sides_known: false`: the plan asks about them and no wall is dropped.
- An assembly the project has no wall type for is counted before anything is ticked and named in the dialog; those walls are
  not applied, because a command would fail one wall at a time.

## Not run

No workspace build and no workspace test: this crate is proven by its own tests on hand-built snapshots, and the card by the
stand-alone check above. The app wiring has not been compiled at all, no window has shown the card, and no real project has
been read.

The document reader has been through two Word documents written for its tests (`tests/fixtures/make.py` writes them), not
through a real specification. It has not read a PDF at all.
