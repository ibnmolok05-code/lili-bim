//! Building-code compliance for Lili BIM, carried over from Bunyan AI.
//!
//! Bunyan is Hassan's structural-engineering program: it reads a building-code document, turns it into reviewed,
//! enforceable rules, checks a model against them, and proposes fixes as a preview. Its host is Revit. This crate is
//! the part of it that belongs in a BIM authoring tool, ported to Rust with no host in it:
//!
//! - [`rule`]: a rule as a code document states it, and the approval that makes it enforceable. An approval is bound
//!   to a hash of the rule's own content, so editing an approved rule returns it to pending, and a rule file can never
//!   approve itself.
//! - [`engine`]: a deterministic check over a [`engine::Building`]. Same model and same rules give the same result in
//!   the same order. "Not checkable" is a severity of its own: missing data, an unknown rule type, a threshold that
//!   cannot be read, or nothing matching the rule's filter all give not-checkable, and never a pass.
//! - [`fixes`]: a plan of commands, each one simulated on a copy of the model and the rule engine run again, with the
//!   errors and not-checkables before and after. The plan is shown before anything is applied; what it will not do by
//!   itself is listed as advice.
//! - [`confirm`]: what will be applied is what was previewed. A plan carries a token over its own commands and over
//!   the model and rules it was planned from; the app hands the token back and the crate says whether to go ahead.
//! - [`delta`]: what changed between two checks, finding by finding, including a rule that left or entered the scope.
//!   The same comparison is the plan preview's side effects.
//! - [`chat`]: a closed list of intents an assistant may ask for, a strict parser with no closest match, and a host
//!   interface with no write method at all.
//! - [`scope`]: whether a rule applies to this building at all. A rule can carry a condition (`height_m > 22.86`),
//!   read by fixed code against numbers the model holds. A rule that leaves the scope is listed with its condition and
//!   counted in nothing; a quantity nobody read makes it not checkable. Neither is ever a pass.
//! - [`codes`]: standards as data. A code set carries the rules of one document edition and the metadata that names
//!   it; a project profile says which approved sets this project is checked against; two sets that constrain the
//!   same thing are reported as a conflict and never resolved. One function decides which rules run, so a check, a
//!   re-check and a fix preview cannot see different rules.
//! - [`snapshot`]: a model as plain data, and the one function that turns it into what the check reads. Filling a
//!   snapshot from the app's own types is a thin layer in the app; the mapping is here and is tested.
//!
//! The crate holds no UI, no network and no host: it is plain data and pure code, so it compiles and its tests run
//! without the desktop. Its messages are structured ([`engine::ViolationCode`]) rather than sentences, so the window
//! can say them in the user's language; [`engine::ViolationCode::english`] is for tests and logs.
//!
//! Not carried over from Bunyan, on purpose: the Revit, AutoCAD and ETABS host layers, DXF reading and writing, the
//! CAD-to-model comparison, the NSGA-II optimizer, and generating a model from a reference drawing.

#![forbid(unsafe_code)]

pub mod chat;
pub mod codes;
pub mod confirm;
pub mod delta;
pub mod engine;
pub mod fixes;
pub mod levels;
pub mod rule;
pub mod scope;
pub mod snapshot;
