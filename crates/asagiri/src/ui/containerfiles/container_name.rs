//! A container's name or ID that may go into the engine's URL as it is, read
//! over its bytes: ASCII letters, digits, `_`, `.` and `-`, not leading with
//! `.` or `-`.

pub(super) fn container_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || matches!(bytes[0], b'.' | b'-') {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'-' => index += 1,
            _ => return false,
        }
    }
    true
}
