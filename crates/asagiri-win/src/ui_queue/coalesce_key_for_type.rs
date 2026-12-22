//! Which event types ui_queue.rs coalesces (`coalesce_key_for_json`).
//! Proved for every type by proofs/win-ui-queue-coalesce-key-for-type.rs.

/// The replaceable latest-state event types: a newer one of each replaces
/// the one still waiting. Every other type (`logs`, `term`, `notice`,
/// `pull`, ...) streams in arrival order.
// The prover reads a const as a function, which needs the lifetime spelled out.
#[allow(clippy::redundant_static_lifetimes)]
const COALESCED: [&'static str; 15] = ["lists", "vm", "state", "status", "dockersock", "docker_state", "usage", "storage", "domains", "prefs", "k8s", "builds", "volumesizes", "diskusage", "updatestate"];

/// The coalescing slot key for an event's `type`: the type itself when it
/// is one of COALESCED, compared exactly; None for every other type.
pub fn coalesce_key_for_type(ty: &str) -> Option<&'static str> {
    let mut index = 0;
    while index < COALESCED.len() {
        if COALESCED[index] == ty {
            return Some(COALESCED[index]);
        }
        index += 1;
    }
    None
}
