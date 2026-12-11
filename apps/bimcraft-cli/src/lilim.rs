//! `.lilim`: the shared Lili model file, as LiliBIM opens it.
//!
//! The container is `lili-doc`'s. What this app adds is its own half: every DXF item is written out
//! and brought in by `import_cad`, the command Import CAD runs, so it lands in the project as a 2D
//! underlay on the lowest level with its layers intact. A STEP solid is carried and reported as
//! kept, not shown until the STEP body reader exists (section 5.1 of the specification).

use bimcraft_core::engine::Session;
use lili_doc::{LilimDoc, Status};
use serde_json::{Value, json};

/// Whether a file name is a `.lilim`, whatever the case of its extension.
pub fn is_lilim(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lilim"))
}

/// Opens a `.lilim` into `s`, and returns what came in and what the open report says.
///
/// `import_cad` reads a file by name, so each DXF entry is written to a temporary file for the
/// length of that one call and removed after it.
pub fn open(s: &mut Session, path: &str) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let (doc, mut report) = LilimDoc::from_bytes(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let mut imports: Vec<Value> = Vec::new();
    for (n, item) in doc.items().iter().enumerate() {
        match item.geometry.as_deref() {
            Some(geometry) if geometry.ends_with(".dxf") => {
                let Some(entry) = doc.entry(geometry) else {
                    report.mark(&item.id, Status::Skipped, Some("missing_entry"));
                    continue;
                };
                let tmp = std::env::temp_dir().join(format!("bimcraft-lilim-{}-{n}.dxf", std::process::id()));
                if let Err(e) = std::fs::write(&tmp, entry) {
                    return Err(format!("{}: {e}", tmp.display()));
                }
                // `position: origin`, so the drawing lands where its own coordinates put it, as in CAD
                // and 3D: the default is `center`, which would move it to the model origin instead.
                let imported = s.execute("import_cad", &json!({ "path": tmp.to_string_lossy(), "position": "origin" }));
                let _ = std::fs::remove_file(&tmp);
                match imported {
                    Ok(v) => imports.push(json!({ "item": item.id, "import": v })),
                    Err(_) => {
                        report.mark(&item.id, Status::Skipped, Some("dxf_not_readable"));
                    }
                }
            }
            Some(_) => {
                report.mark(&item.id, Status::KeptNotShown, Some("not_a_drawing"));
            }
            None => {
                report.mark(&item.id, Status::Lowered, Some("no_geometry"));
            }
        }
    }
    eprint!("{}", report.to_text());
    Ok(json!({ "app": "bim", "imports": imports, "report": report }))
}
