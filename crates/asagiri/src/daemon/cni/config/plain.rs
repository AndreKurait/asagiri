//! `^[A-Za-z0-9][A-Za-z0-9_.-]*$`: a plugin type that names a file in a bin
//! dir, never a path, `..` or a hidden or option-like name.

pub(super) fn plain(kind: &str) -> bool {
    let bytes = kind.as_bytes();
    if bytes.is_empty() || !matches!(bytes[0], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
