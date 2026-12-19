//! Docker's volume name rule, `[a-zA-Z0-9][a-zA-Z0-9_.-]*`, checked before a
//! removed volume's name is joined to the store root: an accepted name holds
//! no `/`, is never `.` or `..`, and never starts with `.`, so it names exactly
//! one child of the root and never a `.removing-*` reclamation directory.

/// Whether `name` is non-empty, starts with an ASCII letter or digit, and holds
/// only ASCII letters, digits, `_`, `.` and `-`.
pub(super) fn valid_volume_name(name: &str) -> bool {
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
