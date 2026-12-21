//! How much of a write a paced chunk takes: what fits in the room the
//! chunk has left, and at least one byte whenever there is data and room,
//! so a chunk never grows past `PACED_CHUNK` (and its length always fits
//! the `u32` header) and a write never stalls. Proved for every fill and
//! length by proofs/init-copy-paced-take.rs.

/// The most a paced chunk carries.
pub(super) const PACED_CHUNK: usize = 64 * 1024;

pub(super) fn paced_take(filled: usize, len: usize) -> usize {
    let room = PACED_CHUNK - filled;
    len.min(room)
}
