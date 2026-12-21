//! A trailing `u32` that older peers leave out.

/// The little-endian `u32` at `pos` and the position after it, `(0, pos)`
/// when `pos` is the end of `buf` (the field was left out), or `None` when
/// 1 to 3 bytes remain or `pos` is past the end.
pub(super) fn opt_u32_at(buf: &[u8], pos: usize) -> Option<(u32, usize)> {
    if pos == buf.len() {
        return Some((0, pos));
    }
    if pos > buf.len() || buf.len() - pos < 4 {
        return None;
    }
    let value = (buf[pos] as u32) | ((buf[pos + 1] as u32) << 8) | ((buf[pos + 2] as u32) << 16) | ((buf[pos + 3] as u32) << 24);
    Some((value, pos + 4))
}
