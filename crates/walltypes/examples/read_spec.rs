//! Read a specification document the way the app does, and print what the crate made of it.
//!
//!     cargo run -p bimcraft-walltypes --example read_spec -- path/to/spec.docx
//!
//! It prints each assembly's code, its thickness and its layers, or the refusal's code and text. Nothing here is part of
//! the crate: it is how a person checks a real document against the reader without the app.

use std::process::ExitCode;

use bimcraft_walltypes::document;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: read_spec <document.docx|document.txt|document.md|document.pdf>");
        return ExitCode::from(2);
    };
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("cannot read {path}");
        return ExitCode::from(2);
    };
    match document::spec(&bytes, &path) {
        Ok(spec) => {
            println!("{} assemblies", spec.assemblies.len());
            for assembly in &spec.assemblies {
                let layers: Vec<String> =
                    assembly.layers.iter().map(|l| format!("{:?} {} {}mm", l.function, l.material, l.thickness_mm)).collect();
                let source = assembly.source.as_deref().map(|s| format!("   [from {s}]")).unwrap_or_default();
                let rating = assembly.fire_rating.as_deref().map(|r| format!("  {r}")).unwrap_or_default();
                println!("{}  {}  {}mm{rating}  {}{source}", assembly.code, assembly.name, assembly.thickness(), layers.join(" / "));
            }
            println!("min exterior thickness: {:?}", spec.min_exterior_thickness_mm);
            println!("fire rating parameter: {:?}", spec.fire_rating_parameter);
            ExitCode::SUCCESS
        }
        Err(problem) => {
            println!("refused: {} ({problem})", problem.code());
            if !problem.advice().is_empty() {
                println!("{}", problem.advice());
            }
            ExitCode::FAILURE
        }
    }
}
