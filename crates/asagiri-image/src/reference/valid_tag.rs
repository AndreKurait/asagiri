//! A tag, read over its bytes: Docker's `[\w][\w.-]{0,127}`, a word byte
//! (ASCII letter, digit or `_`) then up to 127 word bytes, `.` or `-`.

pub(super) fn valid_tag(t: &[u8]) -> bool {
    if t.is_empty() || t.len() > 128 || t[0] == b'.' || t[0] == b'-' {
        return false;
    }
    let mut index = 0usize;
    while index < t.len() {
        if !matches!(t[index], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
