//! A big-endian unsigned number of one to eight bytes (a binary plist's
//! integers, offsets and object references); none for no bytes or for more
//! than eight, which would not fit in 64 bits. The value is gathered in a
//! `u64`; a `usize` keeps its low bits, which is all of it on a 64-bit host.

pub(super) fn read_be_uint(b: &[u8]) -> Option<usize> {
    if b.is_empty() || b.len() > 8 {
        return None;
    }
    let mut v = 0u64;
    let mut i = 0;
    while i < b.len() {
        v = (v << 8) | (b[i] as u64);
        i += 1;
    }
    Some(v as usize)
}
