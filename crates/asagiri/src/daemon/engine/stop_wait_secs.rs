//! A `docker stop` timeout in seconds as the seconds to wait (`stop_wait`).
//! Proved for every `i64` by proofs/asagiri-engine-stop-wait-secs.rs.

/// "As long as it takes": a year. Also the longest wait, so that adding
/// the wait to an `Instant` cannot overflow and panic.
const STOP_WAIT_FOREVER_SECS: u64 = 365 * 86_400;

pub(super) fn stop_wait_secs(secs: i64) -> u64 {
    if secs < 0 { STOP_WAIT_FOREVER_SECS } else { std::cmp::min(secs as u64, STOP_WAIT_FOREVER_SECS) }
}
