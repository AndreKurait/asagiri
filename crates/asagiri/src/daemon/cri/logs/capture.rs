//! ExecSync's capture: how much of one write a stream keeps under the cap
//! both streams share. The Verus contract uses this body.

/// ExecSync's output cap: both streams together, so the response fits
/// in a gRPC message (16 MiB); DESIGN.md 9.5 says 16 MiB a stream.
pub(super) const MAX_CAPTURE: usize = 16 * 1024 * 1024 - 64 * 1024;

/// Appends to `buf` what of `data` fits beside `other` bytes of the other
/// stream, and says whether any of `data` was dropped.
pub(super) fn capture(buf: &mut Vec<u8>, other: usize, data: &[u8]) -> bool {
    let room = MAX_CAPTURE.saturating_sub(buf.len() + other);
    buf.extend_from_slice(&data[..data.len().min(room)]);
    data.len() > room
}
