//! Whether a BuildKit session id may be registered: 1 to 256 bytes, each an
//! ASCII letter or digit, `-`, `_` or `.` (so no `/`, no control byte and
//! no empty id). The iterator test of the old code is written as a loop.

pub(super) fn valid_session_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 256 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.') {
            return false;
        }
        index += 1;
    }
    true
}
