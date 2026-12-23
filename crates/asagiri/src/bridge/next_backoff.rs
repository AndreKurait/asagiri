//! The engine start's back-off once a start has ended, in whole seconds:
//! after a start that followed a failed one it doubles, up to
//! RETRY_MOST_SECS; after any other it is RETRY_AFTER_SECS again. The flag
//! is whether the back-off has just reached RETRY_MOST_SECS (the one note
//! that a start keeps failing). Proved for every input by
//! proofs/asagiri-bridge-next-backoff.rs.

/// The first back-off after a failed start, in seconds.
pub(super) const RETRY_AFTER_SECS: u64 = 5;

/// The longest back-off, in seconds.
pub(super) const RETRY_MOST_SECS: u64 = 300;

pub(super) fn next_backoff(failed_before: bool, was: u64) -> (u64, bool) {
    let next = if !failed_before {
        RETRY_AFTER_SECS
    } else if was > RETRY_MOST_SECS / 2 {
        RETRY_MOST_SECS
    } else {
        was * 2
    };
    (next, next == RETRY_MOST_SECS && was < RETRY_MOST_SECS)
}
