//! The first byte of a text that would forge a field or a line of the
//! tab-separated mount line the guest parses: a tab, newline, carriage
//! return or NUL. None when the text holds none of them.

pub(super) fn wire_separator(s: &[u8]) -> Option<u8> {
    let mut index = 0usize;
    while index < s.len() {
        if matches!(s[index], b'\t' | b'\n' | b'\r' | 0) {
            return Some(s[index]);
        }
        index += 1;
    }
    None
}
