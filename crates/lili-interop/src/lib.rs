//! `lili-interop` — the one implementation of the contract every Lili app shares.
//!
//! Apps implement thin adapters over these modules; nothing here is app-specific
//! and nothing here launches another process. The Hub is the only component that
//! routes files between apps.
//!
//! See `docs/interop.md` for the prose contract.

/// The contract version this crate implements, and the number apps and the Hub compare.
///
/// The rule: this moves whenever the behaviour an app can observe moves - an exit code,
/// a failure code, a field's meaning - and not only when the envelope's shape does. 1.3 is
/// the release where an unknown handoff version answers 3 instead of 4 and two failure
/// codes were added; the envelope's shape did not change, and an app that keys off this
/// value to decide how to read a handoff would have been told nothing had.
///
/// The crate declares it so no app has to guess it, and `VENDORED.toml` records it when
/// the crate is vendored. If two copies disagree about this value, one of them is wrong.
pub const CONTRACT_VERSION: &str = "1.4";

pub mod argv;
pub mod canonical;
pub mod exit;
pub mod fonts;
pub mod handoff;
pub mod hash;
pub mod license;
pub mod presets;
pub mod project;
pub mod sig;
pub mod version;

pub use argv::{parse_args, ArgError, Args};
pub use exit::Exit;
pub use fonts::{EmbedDenied, EmbedTarget, FontFamily, FontIndex};
pub use handoff::{Envelope, EnvelopeError, FailureCode, FileRef, HandoffError, Intent, RunResult};
pub use license::{check_key_for, Entitlement, LicenseError};
pub use presets::Preset;
pub use project::{ChainStep, Kind, Output, Project, ProjectError};

#[cfg(test)]
mod contract_version_tests {
    /// The value an app records in VENDORED.toml. A test so a bump is a deliberate edit
    /// to two places rather than one place and a memory.
    #[test]
    fn the_contract_version_is_what_this_crate_speaks() {
        assert_eq!(super::CONTRACT_VERSION, "1.4");
        assert!(crate::version::Version::parse(super::CONTRACT_VERSION).is_some());
    }
}
