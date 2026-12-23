//! Docker context names that cannot escape `contexts/meta/`. Proved for every
//! name by proofs/asagiri-dockerctx-valid-name.rs.

/// Validates a docker context name so it cannot escape `contexts/meta/`:
/// nonempty, not `.` or `..`, and only ASCII letters, digits, `_`, `.`, `-`.
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || name == "." || name == ".." {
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
