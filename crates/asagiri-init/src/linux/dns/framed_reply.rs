//! The reply in `u16 len | reply` (the length big-endian, as DNS over TCP
//! frames it), once all of it is there: `None` while the two length bytes
//! or any byte of the reply are missing. Bytes after the reply are not part
//! of it.

pub(super) fn framed_reply(got: &[u8]) -> Option<&[u8]> {
    if got.len() < 2 {
        return None;
    }
    let len = got[0] as usize * 256 + got[1] as usize;
    if got.len() - 2 < len {
        return None;
    }
    Some(&got[2..2 + len])
}
