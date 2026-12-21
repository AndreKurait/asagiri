//! A binary plist object's length and where its contents start, for the
//! object whose marker byte sits just before `pos` and has `low` as its low
//! nibble. Below 15 that nibble is the length itself. At 15 the length is an
//! integer object at `pos`: a marker `0x1k` followed by `2^k` big-endian
//! bytes, read with `read` (`read_be_uint`); none when the marker is not an
//! integer, its bytes run past `buf`, or `read` gives none.

pub(super) fn bplist_len(buf: &[u8], pos: usize, low: u8, read: impl Fn(&[u8]) -> Option<usize>) -> Option<(usize, usize)> {
    if low != 0x0f {
        return Some((low as usize, pos));
    }
    let marker = *buf.get(pos)?;
    if (marker >> 4) != 0x1 {
        return None;
    }
    let nbytes = 1usize << (marker & 0x0f);
    let end = pos.checked_add(1)?.checked_add(nbytes)?;
    if end > buf.len() {
        return None;
    }
    let len = read(&buf[pos + 1..end])?;
    Some((len, end))
}
