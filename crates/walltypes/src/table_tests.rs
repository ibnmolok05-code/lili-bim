//! The table reader's tests: the spec a table becomes, and every shape it refuses.

use crate::docx;
use crate::spec::{Function, Problem as SpecProblem};
use crate::table::{self, Problem};

const SPEC: &[u8] = include_bytes!("../tests/fixtures/spec.docx");

fn lines(rows: &[&str]) -> Vec<String> {
    let mut out = vec!["Wall types".to_string()];
    out.extend(rows.iter().map(|r| r.to_string()));
    out
}

const HEADER: &str = "Code\tName\tExterior\tFire rating\tLayers";

#[test]
fn a_document_becomes_the_spec_it_names() {
    let spec = table::read(&docx::text(SPEC).expect("a document")).expect("a table this reads");
    assert_eq!(spec.assemblies.len(), 2);
    let ext = &spec.assemblies[0];
    assert_eq!(ext.code, "EXT-300");
    assert_eq!(ext.name, "External wall, 300");
    assert_eq!(ext.exterior, Some(true));
    assert_eq!(ext.fire_rating.as_deref(), Some("EI 60"));
    assert_eq!(ext.layers.len(), 3);
    assert_eq!(ext.layers[1].function, Function::Structure);
    assert_eq!(ext.layers[1].material, "concrete");
    assert_eq!(ext.thickness(), 330.0);
    assert_eq!(spec.assemblies[1].exterior, Some(false));
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0), "the line under the table sets the least exterior thickness");
    assert_eq!(spec.fire_rating_parameter.as_deref(), Some("FireRating"), "and the parameter the rating lives in");
}

#[test]
fn a_document_with_no_assembly_table_is_refused() {
    assert_eq!(table::read(&["Wall types".to_string(), "Nothing here".to_string()]), Err(Problem::NoTable));
}

#[test]
fn a_table_without_a_layer_column_is_refused() {
    let lines = lines(&["Code\tName\tExterior", "EXT-300\tExternal\tExterior"]);
    assert_eq!(table::read(&lines), Err(Problem::MissingColumn("layers")));
}

#[test]
fn a_row_that_does_not_have_the_headers_cells_is_refused() {
    let lines = lines(&[HEADER, "EXT-300\tExternal\tExterior"]);
    assert_eq!(table::read(&lines), Err(Problem::BadRow { line: 3, cells: 3, expected: 5 }));
}

#[test]
fn an_exterior_cell_that_says_neither_is_refused() {
    let lines = lines(&[HEADER, "EXT-300\tExternal\toutside-ish\tEI 60\t300 concrete structure"]);
    assert_eq!(table::read(&lines), Err(Problem::BadExterior { line: 3, cell: "outside-ish".to_string() }));
}

#[test]
fn a_layer_cell_that_does_not_follow_the_grammar_is_refused() {
    for cell in ["300 concrete", "300 concrete something", "concrete 300 structure", "300 structure"] {
        let row = format!("EXT-300\tExternal\tExterior\tEI 60\t{cell}");
        let lines = lines(&[HEADER, &row]);
        assert_eq!(table::read(&lines), Err(Problem::BadLayer { line: 3, cell: cell.to_string() }), "{cell}");
    }
}

#[test]
fn a_row_with_no_code_is_refused() {
    let lines = lines(&[HEADER, " \tExternal\tExterior\tEI 60\t300 concrete structure"]);
    assert_eq!(table::read(&lines), Err(Problem::EmptyCode { line: 3 }));
}

#[test]
fn a_thickness_that_is_not_a_number_is_refused() {
    let lines = lines(&[HEADER, "EXT-300\tExternal\tExterior\tEI 60\tthree hundred concrete structure"]);
    assert_eq!(table::read(&lines), Err(Problem::BadLayer { line: 3, cell: "three hundred concrete structure".to_string() }));
}

#[test]
fn a_table_whose_assemblies_do_not_make_a_spec_is_refused() {
    let row = "EXT-300\tExternal\tExterior\tEI 60\t300 concrete structure";
    let lines = lines(&[HEADER, row, row]);
    assert_eq!(
        table::read(&lines),
        Err(Problem::Spec(SpecProblem::DuplicateCode("EXT-300".to_string()))),
        "two assemblies of one code are refused by the spec, and the table passes that on"
    );
}

#[test]
fn a_table_with_only_a_header_is_refused() {
    assert_eq!(table::read(&lines(&[HEADER])), Err(Problem::NoRows));
}

#[test]
fn a_layer_cell_may_hold_one_layer() {
    let lines = lines(&[HEADER, "INT-100\tPartition\tInterior\t-\t100 block structure"]);
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies[0].layers.len(), 1);
    assert_eq!(spec.assemblies[0].fire_rating, None, "a dash is no rating, not a rating of a dash");
}

#[test]
fn a_line_that_ends_the_table_does_not_end_the_document() {
    // A second table of another shape, then the limits a specification names after its tables: the assembly table is read,
    // and so is the line below.
    let lines: Vec<String> = [
        "Code\tName\tExterior\tFire rating\tLayers",
        "EXT-300\tExternal wall\tExterior\tEI 60\t15 plaster finish; 280 concrete structure; 15 plaster finish",
        "Note\tMerged across two columns",
        "Min exterior thickness: 200",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies.len(), 1);
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0), "read after the table ended");
}

#[test]
fn a_value_under_a_header_that_names_no_column_is_refused() {
    // A header merged across two columns the rows below keep apart: the first is the rating, the second is nothing the
    // document names, and a value in it could be the one that decides the wall.
    let lines: Vec<String> = [
        "Code\tName\tExterior\tFire rating\t\tLayers",
        "EXT-300\tExternal wall\tExterior\tEI 60\tboth faces\t15 plaster finish; 280 concrete structure",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    assert_eq!(
        table::read(&lines),
        Err(Problem::UnnamedColumn { line: 2, column: 5, cell: "both faces".to_string() }),
        "the column the header does not name holds a value"
    );
}

#[test]
fn an_empty_column_under_a_merged_header_costs_nothing() {
    let lines: Vec<String> = [
        "Code\tName\tExterior\tFire rating\t\tLayers",
        "EXT-300\tExternal wall\tExterior\tEI 60\t\t15 plaster finish; 280 concrete structure",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies.len(), 1);
    assert_eq!(spec.assemblies[0].fire_rating.as_deref(), Some("EI 60"));
}
