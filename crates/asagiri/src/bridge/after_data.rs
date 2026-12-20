//! A connection's writer after it has handed on one DATA frame: whether to
//! acknowledge now and what is left to acknowledge. Proved for every count
//! by proofs/asagiri-bridge-after-data.rs.

/// `done` bytes handed on since the last ACK, then `len` more; `broken`
/// once the daemon's side is gone (what arrives is then acknowledged at
/// once), `credit` when the connection is acknowledged at all, an ACK due
/// once `every` bytes are waiting. Returns what waits after this frame and
/// the ACK to send, if one is due: all `done + len` bytes, after which
/// nothing waits.
pub(super) fn after_data(done: usize, len: usize, broken: bool, credit: bool, every: usize) -> (usize, Option<u32>) {
    let total = done + len;
    if credit && (total >= every || broken) {
        (0, Some(total as u32))
    } else {
        (total, None)
    }
}
