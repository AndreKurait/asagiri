//! XDR variable-length opaque data in a call's arguments: a big-endian
//! length word, that many bytes, then padding to a multiple of four.

/// The opaque at `pos` in `b`: the position after it and its bytes. When
/// `b` is too short, `None` and the position reading reached: `pos` when
/// the length word is missing, just past it when the bytes are. The last
/// opaque's padding may be missing, so the position can pass `b.len()` by
/// up to three; every later read then finds nothing.
pub(super) fn read_opaque(b: &[u8], pos: usize) -> (usize, Option<&[u8]>) {
    if pos > b.len() || b.len() - pos < 4 {
        return (pos, None);
    }
    let len = (b[pos] as usize) * 0x100_0000 + (b[pos + 1] as usize) * 0x1_0000 + (b[pos + 2] as usize) * 0x100 + b[pos + 3] as usize;
    let start = pos + 4;
    if len > b.len() - start {
        return (start, None);
    }
    let end = start + len;
    (end + (4 - len % 4) % 4, Some(&b[start..end]))
}
