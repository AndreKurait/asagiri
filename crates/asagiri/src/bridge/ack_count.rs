//! The count an ACK frame carries. Proved for every frame by
//! proofs/asagiri-bridge-ack-count.rs.

/// The bytes an ACK frame acknowledges: its first four data bytes as a
/// big-endian `u32` (anything after them is ignored); None when it has
/// fewer than four.
pub(super) fn ack_count(data: &[u8]) -> Option<usize> {
    if data.len() < 4 {
        return None;
    }
    let n = ((data[0] as u32) << 24) | ((data[1] as u32) << 16) | ((data[2] as u32) << 8) | (data[3] as u32);
    Some(n as usize)
}
