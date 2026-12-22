//! Docker's restart backoff, in milliseconds: 100 ms doubling with each
//! attempt, capped at one minute. Proved for every attempt by
//! proofs/asagiri-engine-restart-backoff-ms.rs.

/// The first restart's delay, in milliseconds.
pub(super) const RESTART_BASE_MS: u64 = 100;
/// The longest delay, one minute, in milliseconds.
pub(super) const RESTART_CAP_MS: u64 = 60_000;

pub(super) fn restart_backoff_ms(attempt: u32) -> u64 {
    let doublings = std::cmp::min(attempt, 10) as u64;
    let delay = RESTART_BASE_MS * (1u64 << doublings);
    std::cmp::min(delay, RESTART_CAP_MS)
}
