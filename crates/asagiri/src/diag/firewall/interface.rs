//! Whether a default route's device name may go into a suggested firewall
//! command: 1 to 15 bytes (IFNAMSIZ with its NUL), each an ASCII letter,
//! digit, `_`, `.` or `-`, and not starting with `-`, so it can be neither a
//! shell metacharacter nor read as an option.

pub(super) fn interface(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() >= 16 || bytes[0] == b'-' {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-') {
            return false;
        }
        i += 1;
    }
    true
}
