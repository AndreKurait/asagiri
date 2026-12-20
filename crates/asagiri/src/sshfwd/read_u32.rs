//! The `uint32` an SSH wire field starts with (RFC 4251 section 5: four
//! bytes, big-endian) and what follows it; None when fewer than four bytes
//! are left.

pub(super) fn read_u32(b: &[u8]) -> Option<(u32, &[u8])> {
    if b.len() < 4 {
        return None;
    }
    let value = b[0] as u32 * 0x100_0000 + b[1] as u32 * 0x1_0000 + b[2] as u32 * 0x100 + b[3] as u32;
    Some((value, &b[4..]))
}
