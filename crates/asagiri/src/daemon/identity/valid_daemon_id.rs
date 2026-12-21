//! The check on a daemon ID read back from `engine-id`, after trimming.

/// Whether the ID is 1 to 128 bytes, each an ASCII letter or digit, `-` or
/// `:`.
pub(super) fn valid_daemon_id(id: &[u8]) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    let mut index = 0usize;
    while index < id.len() {
        if !matches!(id[index], b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b':') {
            return false;
        }
        index += 1;
    }
    true
}
