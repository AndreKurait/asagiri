//! The fixed bytes in front of a `Data` frame's payload.

/// `len: u32 LE | kind: u16 LE | stream: u32 LE` for a `Data` frame of
/// `len` payload bytes, where `len` on the wire counts the kind, the stream
/// and the payload.
pub(super) fn data_header_bytes(stream: u32, len: usize, kind: u16) -> [u8; 10] {
    let n = (2 + 4 + len) as u32;
    [
        n as u8,
        (n >> 8) as u8,
        (n >> 16) as u8,
        (n >> 24) as u8,
        kind as u8,
        (kind >> 8) as u8,
        stream as u8,
        (stream >> 8) as u8,
        (stream >> 16) as u8,
        (stream >> 24) as u8,
    ]
}
