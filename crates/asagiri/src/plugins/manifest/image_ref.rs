//! An image reference as far as its letters go; the engine parses it again:
//! 1 to 255 bytes of ASCII letters, digits, `.`, `_`, `-`, `/`, `:` and `@`,
//! not starting with `-`, `/`, `.` or `:`.

#[allow(clippy::manual_is_ascii_check)]
pub(super) fn image_ref(s: &str) -> bool {
    let s = s.as_bytes();
    if s.is_empty() || s.len() > 255 || matches!(s[0], b'-' | b'/' | b'.' | b':') {
        return false;
    }
    let mut index = 0usize;
    while index < s.len() {
        if !matches!(s[index], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'/' | b':' | b'@') {
            return false;
        }
        index += 1;
    }
    true
}
