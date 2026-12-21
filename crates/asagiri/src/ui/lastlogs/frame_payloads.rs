//! The payloads of a `/containers/{id}/logs` answer for a container without
//! a TTY, one after another: each frame is `[stream, 0, 0, 0, length u32
//! BE]` and then the data, the last one cut where the body ends; fewer than
//! 8 bytes left are no frame and are dropped.

pub(super) fn frame_payloads(body: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(body.len());
    let mut rest = body;
    while rest.len() >= 8 {
        let len = (rest[4] as usize) * 0x100_0000 + (rest[5] as usize) * 0x1_0000 + (rest[6] as usize) * 0x100 + rest[7] as usize;
        let end = 8 + std::cmp::min(len, rest.len() - 8);
        text.extend_from_slice(&rest[8..end]);
        rest = &rest[end..];
    }
    text
}
