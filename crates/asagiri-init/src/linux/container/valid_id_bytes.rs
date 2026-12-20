//! A container or exec id, read over its bytes: one or more ASCII letters,
//! digits, `-` and `_`, so it can never name another directory.

/// Whether `id` is nonempty and every byte is an ASCII letter, digit, `-` or
/// `_` (no `/`, `.`, NUL, space or non-ASCII byte).
pub(super) fn valid_id_bytes(id: &[u8]) -> bool {
    if id.is_empty() {
        return false;
    }
    let mut index = 0usize;
    while index < id.len() {
        if !matches!(id[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_') {
            return false;
        }
        index += 1;
    }
    true
}
