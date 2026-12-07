//! The review card compiled on its own: the app's `lang` stood in for, `egui` and `bimcraft-walltypes` real, and
//! `bimcraft-core` nowhere, since the core cannot be built on a small machine.
//!
//! `cargo test` here compiles `crates/ui-egui/src/walltypes_card.rs` and draws it in real frames. That proves the file
//! compiles and runs. It does not prove it compiles inside `bimcraft-ui-egui`, where the real `lang` is, and it is not a
//! screen.
pub mod lang;
#[path = "../../../ui-egui/src/walltypes_card.rs"]
pub mod walltypes_card;
#[cfg(test)]
mod frame;
