//! Where a report section that is too long is cut, keeping its start.

/// None when `text` fits in `max` bytes. Otherwise the largest index at most
/// `max` that starts a character: 0, or one whose byte is not a UTF-8
/// continuation byte (`10xxxxxx`). The kept part is `text[..to]`.
pub(super) fn first_cut(text: &[u8], max: usize) -> Option<usize> {
    if text.len() <= max {
        return None;
    }
    let mut to = max;
    while to > 0 && matches!(text[to], 0x80..=0xbf) {
        to -= 1;
    }
    Some(to)
}
