//! The bounds check under every field the wire decoder reads.

/// The `n` bytes of `buf` at `pos` and the position just after them, or
/// `None` when fewer than `n` bytes remain (including when `pos + n` would
/// overflow).
pub(super) fn take_bytes(buf: &[u8], pos: usize, n: usize) -> Option<(&[u8], usize)> {
    let end = pos.checked_add(n)?;
    if end > buf.len() {
        return None;
    }
    Some((&buf[pos..end], end))
}
