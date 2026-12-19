//! A frame's 9-byte header: kind, connection id (u32 BE), data length
//! (u32 BE). Proved for every input by proofs/win-serve-header.rs.

/// `len` is written as `len as u32`: callers keep it at most MAX_FRAME.
pub(super) fn header(kind: u8, id: u32, len: usize) -> [u8; 9] {
    let n = len as u32;
    [kind, (id >> 24) as u8, (id >> 16) as u8, (id >> 8) as u8, id as u8, (n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, n as u8]
}
