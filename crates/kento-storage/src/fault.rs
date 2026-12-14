//! Test-only abort points for interruption tests.
//!
//! With the `fault-injection` feature, [`hit`] aborts the process when the
//! `KENTO_FAULT_AT` environment variable equals the stage name, simulating the
//! app being terminated at that point. Without the feature it compiles to
//! nothing. Tests re-run their own binary as a child process with the variable
//! set, then reopen the library and check what survived.

/// Abort the process if `KENTO_FAULT_AT` names `stage` (feature
/// `fault-injection` only; a no-op otherwise).
#[cfg(feature = "fault-injection")]
pub fn hit(stage: &str) {
    if std::env::var("KENTO_FAULT_AT").is_ok_and(|s| s == stage) {
        std::process::abort();
    }
}

/// Abort the process if `KENTO_FAULT_AT` names `stage` (feature
/// `fault-injection` only; a no-op otherwise).
#[cfg(not(feature = "fault-injection"))]
#[inline(always)]
pub const fn hit(_stage: &str) {}
