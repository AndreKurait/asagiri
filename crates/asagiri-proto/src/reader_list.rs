//! Where a length-prefixed string list ends in a frame the decoder reads.

/// The position just after `count` items starting at `start` in `buf`, each
/// a little-endian u32 length and that many bytes: `Truncated` as soon as an
/// item's length or bytes do not fit, `BadUtf8` as soon as `valid` (given the
/// item's byte range in `buf`) refuses one.
pub(super) fn list_end(buf: &[u8], start: usize, count: u32, valid: impl Fn(usize, usize) -> bool) -> Result<usize, crate::DecodeError> {
    let mut pos = start;
    let mut left = count;
    while left > 0 {
        if pos > buf.len() || buf.len() - pos < 4 {
            return Err(crate::DecodeError::Truncated);
        }
        let body = pos + 4;
        let n = ((buf[pos] as u32) | ((buf[pos + 1] as u32) << 8) | ((buf[pos + 2] as u32) << 16) | ((buf[pos + 3] as u32) << 24)) as usize;
        if buf.len() - body < n {
            return Err(crate::DecodeError::Truncated);
        }
        let end = body + n;
        if !valid(body, end) {
            return Err(crate::DecodeError::BadUtf8);
        }
        pos = end;
        left -= 1;
    }
    Ok(pos)
}
