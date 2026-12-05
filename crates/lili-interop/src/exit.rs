//! One set of exit codes for every app and for the Hub's `handoff` verb.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Exit {
    Ok = 0,
    /// Bad arguments.
    BadArgs = 2,
    /// Input file missing, unreadable, or failed its sha256 check.
    FileMissing = 3,
    /// Format or contract version not supported.
    Unsupported = 4,
    /// License or entitlement refused.
    License = 5,
    /// Export failed.
    ExportFailed = 6,
    /// Hub only: the target app is not installed or cannot accept the intent.
    TargetMissing = 7,
    /// Hub only: the Hub executable could not be found.
    HubMissing = 8,
}

impl Exit {
    pub fn code(self) -> i32 {
        self as i32
    }
}
