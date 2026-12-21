//! The fixed bytes in front of a `Chunk` frame's data.

/// `len: u32 LE | kind: u16 LE | stream: u32 LE | seq: u32 LE | fin: u8`
/// for a `Chunk` frame of `len` data bytes, where `len` on the wire counts
/// everything after itself.
pub(super) fn chunk_header_bytes(stream: u32, seq: u32, fin: bool, len: usize, kind: u16) -> [u8; 15] {
    let n = (2 + 9 + len) as u32;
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
        seq as u8,
        (seq >> 8) as u8,
        (seq >> 16) as u8,
        (seq >> 24) as u8,
        fin as u8,
    ]
}
