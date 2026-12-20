//! Docker's volume name rule, `[a-zA-Z0-9][a-zA-Z0-9_.-]*`, checked before a
//! name becomes a directory under `/var/lib/asagiri/volumes`: an accepted
//! name holds no `/` and no NUL, never starts with `.`, and so names exactly
//! one child of the volumes directory.

/// Whether `name` is non-empty, starts with an ASCII letter or digit, and
/// holds only ASCII letters, digits, `_`, `.` and `-`.
pub(super) fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    match bytes[0] {
        b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => {}
        _ => return false,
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
