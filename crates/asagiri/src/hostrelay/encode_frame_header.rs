//! The 9-byte header in front of every relay frame: the kind, then the
//! connection id and the data length, each as a big-endian u32 (the bytes
//! of `u32::to_be_bytes`).

pub(super) fn encode_frame_header(kind: u8, id: u32, len: u32) -> [u8; 9] {
    // Kind, then the id and the length, each big-endian.
    [kind, (id >> 24) as u8, (id >> 16) as u8, (id >> 8) as u8, id as u8, (len >> 24) as u8, (len >> 16) as u8, (len >> 8) as u8, len as u8]
}
