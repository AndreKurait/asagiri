//! The 9-byte header in front of every bridge frame: the kind, then the
//! connection id and the data length, each as a big-endian u32 (the bytes
//! of `u32::to_be_bytes`). Proved with `decode_header` by
//! proofs/asagiri-bridge-frame-header.rs. The length is sent as its low 32
//! bits (senders keep it at most 64 KiB).

pub(super) fn header(kind: u8, id: u32, len: usize) -> [u8; 9] {
    let len = len as u32;
    // Kind, then the id and the length, each big-endian.
    [kind, (id >> 24) as u8, (id >> 16) as u8, (id >> 8) as u8, id as u8, (len >> 24) as u8, (len >> 16) as u8, (len >> 8) as u8, len as u8]
}
