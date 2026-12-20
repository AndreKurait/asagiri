//! The balloon size in KiB from /proc/vmstat's `balloon_inflate` and
//! `balloon_deflate` page counts, read as `str::lines`, `strip_prefix`,
//! `str::trim` and `str::parse::<u64>` (`trim` and `parse`) read them: the
//! last line for each count is the one that counts, and the size is None
//! unless both read.

/// What starts the line with the count of pages put in the balloon.
#[allow(clippy::byte_char_slices)]
const INFLATE: [u8; 16] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' '];

/// What starts the line with the count of pages taken out of it.
#[allow(clippy::byte_char_slices)]
const DEFLATE: [u8; 16] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' '];

pub(super) fn vmstat_balloon(s: &[u8], page_kib: u64, trim: impl Fn(&[u8]) -> &[u8], parse: impl Fn(&[u8]) -> Option<u64>) -> Option<u64> {
    let mut inflate = None;
    let mut deflate = None;
    let mut line = 0usize;
    while line < s.len() {
        let mut end = line;
        while end < s.len() && s[end] != b'\n' {
            end += 1;
        }
        // A line's `\r` before its `\n`, which `str::lines` drops, is white
        // space that `trim` drops too.
        let text = &s[line..end];
        if text.len() >= INFLATE.len() && &text[..INFLATE.len()] == INFLATE.as_slice() {
            inflate = parse(trim(&text[INFLATE.len()..]));
        } else if text.len() >= DEFLATE.len() && &text[..DEFLATE.len()] == DEFLATE.as_slice() {
            deflate = parse(trim(&text[DEFLATE.len()..]));
        }
        // Past the line's `\n`, or at the end of the text.
        line = if end < s.len() { end + 1 } else { end };
    }
    Some(inflate?.saturating_sub(deflate?).saturating_mul(page_kib))
}
