//! Whether a pod id may name a CNI cache file `<dir>/<pod-id>.json`: 1 to
//! 128 bytes, starting with an ASCII letter or digit, holding only ASCII
//! letters, digits and `_-.`, and never two dots in a row. Such an id holds
//! no `/` or NUL and cannot be `..` or start a hidden file name.

pub(super) fn pod_id_ok(pod_id: &str) -> bool {
    let bytes = pod_id.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 || !matches!(bytes[0], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'-' | b'.') {
            return false;
        }
        if bytes[index] == b'.' && index + 1 < bytes.len() && bytes[index + 1] == b'.' {
            return false;
        }
        index += 1;
    }
    true
}
