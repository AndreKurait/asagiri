//! How much of one arriving slice belongs to a request body that still has
//! `rem` bytes to go: the share auth proxy forwards exactly `take` bytes to the
//! local service and keeps `left` for the next slice, so the bytes after a
//! Content-Length body (a pipelined second request) are never forwarded.
//! proofs/asagiri-share-body-take.rs verifies this exact function with Verus.

pub(super) fn body_take(rem: u64, len: usize) -> (usize, u64) {
    let take = rem.min(len as u64) as usize;
    (take, rem - take as u64)
}
