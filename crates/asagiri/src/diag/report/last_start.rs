//! Where the kept end of a log that is too long starts.

/// 0 when `text` fits in `max` bytes. Otherwise the window starts at the
/// first character boundary at or after `text.len() - max` (an index whose
/// byte is not a UTF-8 continuation byte, `10xxxxxx`, or the end), and the
/// result is just past the first `\n` from the byte before the window on, so
/// that a line cut in the middle is dropped and one the window starts is kept;
/// with no `\n` there, the window's start.
pub(super) fn last_start(text: &[u8], max: usize) -> usize {
    if text.len() <= max {
        return 0;
    }
    let mut from = text.len() - max;
    while from < text.len() && matches!(text[from], 0x80..=0xbf) {
        from += 1;
    }
    // From the byte before the window: when it ends a line, the window starts
    // a whole one, and it is kept.
    let mut at = from - 1;
    while at < text.len() {
        if text[at] == b'\n' {
            return at + 1;
        }
        at += 1;
    }
    from
}
