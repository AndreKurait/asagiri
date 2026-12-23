//! A D-Bus `u32` from its 4 bytes in the message's byte order.
//! `u32::from_le_bytes`/`from_be_bytes` of the old code are written as
//! shifts, so the proof sees them; any other length panics as before.

pub(super) fn read_u32_raw(bytes: &[u8], le: bool) -> u32 {
    if bytes.len() != 4 {
        panic!("a D-Bus u32 is 4 bytes");
    }
    let (b0, b1, b2, b3) = (u32::from(bytes[0]), u32::from(bytes[1]), u32::from(bytes[2]), u32::from(bytes[3]));
    if le { b0 | (b1 << 8) | (b2 << 16) | (b3 << 24) } else { (b0 << 24) | (b1 << 16) | (b2 << 8) | b3 }
}
