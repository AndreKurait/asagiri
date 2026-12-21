//! What a finished start command's exit means. asagiri-start's success means
//! it saw the daemon's socket; its exit 1 (no socket yet) may still end with
//! the daemon up, so it is not a failure; systemctl's success only means the
//! service is starting, and any other exit of either is a failure. Proved
//! for every exit by proofs/asagiri-bridge-start-outcome.rs.

/// How a start that did not fail ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StartOutcome { SocketCreated, Starting }

pub(super) fn start_outcome(asagiri_start: bool, success: bool, code: Option<i32>) -> Option<StartOutcome> {
    if asagiri_start && success {
        return Some(StartOutcome::SocketCreated);
    }
    if success || (asagiri_start && code == Some(1)) {
        return Some(StartOutcome::Starting);
    }
    None
}
