//! When a connection whose bridge keeps dying as it starts has waited long
//! enough to be told why. Proved for every wait by
//! proofs/win-serve-gave-up.rs.

/// One try of the bridge every this many milliseconds (BRIDGE_RETRY).
pub(super) const BRIDGE_RETRY_MS: u64 = 500;
/// How long the bridge is retried, in milliseconds (BRIDGE_WAIT).
pub(super) const BRIDGE_WAIT_MS: u64 = 10_000;

/// `waited_ns` is `Duration::as_nanos` of the time waited so far.
pub(super) fn gave_up_ns(waited_ns: u128) -> bool {
    waited_ns + BRIDGE_RETRY_MS as u128 * 1_000_000 > BRIDGE_WAIT_MS as u128 * 1_000_000
}
