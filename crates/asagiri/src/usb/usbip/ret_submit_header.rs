//! RET_SUBMIT's 48-byte header, the answer to one URB, before its data:
//! twelve big-endian 32-bit words, the command, the URB's seqnum, three
//! zero words (devid, direction, endpoint), the status, the bytes
//! transferred (`actual`, as Linux's signed int) and five zero words (start
//! frame, packets, error count and the 8-byte setup). Proved for every
//! input by proofs/asagiri-usbip-ret-header.rs.

/// The command code of RET_SUBMIT.
pub(super) const RET_SUBMIT: u32 = 3;

pub(super) fn ret_submit_header(seq: u32, status: i32, actual: usize) -> Vec<u8> {
    let words = [RET_SUBMIT, seq, 0, 0, 0, status as u32, actual as i32 as u32, 0, 0, 0, 0, 0];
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
