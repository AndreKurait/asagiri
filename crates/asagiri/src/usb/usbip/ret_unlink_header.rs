//! RET_UNLINK, the whole 48-byte answer to CMD_UNLINK: twelve big-endian
//! 32-bit words, the command, the CMD_UNLINK's seqnum, three zero words
//! (devid, direction, endpoint), the status and six zero words. Proved for
//! every input by proofs/asagiri-usbip-ret-header.rs.

/// The command code of RET_UNLINK.
pub(super) const RET_UNLINK: u32 = 4;

pub(super) fn ret_unlink_header(seq: u32, status: i32) -> Vec<u8> {
    let words = [RET_UNLINK, seq, 0, 0, 0, status as u32, 0, 0, 0, 0, 0, 0];
    let mut m = Vec::with_capacity(48);
    let mut index = 0usize;
    while index < words.len() {
        let w = words[index];
        m.push((w >> 24) as u8);
        m.push((w >> 16) as u8);
        m.push((w >> 8) as u8);
        m.push(w as u8);
        index += 1;
    }
    m
}
