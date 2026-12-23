//! The reconnect delay in microseconds: 500 ms doubled once per failed attempt
//! up to six times and capped at 30 s, then scaled to 50-150 % by the low
//! digits of `hash` (a random value) so a fleet of clients doesn't reconnect
//! in lockstep. proofs/asagiri-share-backoff-micros.rs verifies this exact
//! function with Verus.

pub(super) fn backoff_micros(attempt: u32, hash: u64) -> u64 {
    let doublings = std::cmp::min(attempt, 6);
    let base_ms = std::cmp::min(500u64 << doublings, 30_000);
    // base_ms * (500 + jitter) / 1000 ms, in microseconds.
    base_ms * (500 + hash % 1000)
}
