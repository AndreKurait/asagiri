//! The filter on which `/dev` nodes devsync creates, replaces or unlinks:
//! `^loop[0-9]+(p[0-9]+)?$`, at most 32 bytes, so no name with a slash, a
//! NUL or any other byte passes (so a name that is not UTF-8 never does).
//! Proved for every byte string by
//! proofs/init-devsync-is-loop-block-name.rs.

/// Matches `^loop[0-9]+(p[0-9]+)?$` (bounded to 32 bytes, no slashes or NULs).
// The pinned Verus has no is_ascii_digit, so the digit range is a pattern.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_loop_block_name(bytes: &[u8]) -> bool {
    if bytes.len() <= 4 || bytes.len() > 32 || bytes[0] != b'l' || bytes[1] != b'o' || bytes[2] != b'o' || bytes[3] != b'p' {
        return false;
    }
    // The loop device number.
    let mut index = 4;
    while index < bytes.len() && matches!(bytes[index], b'0'..=b'9') {
        index += 1;
    }
    if index == 4 {
        return false;
    }
    if index == bytes.len() {
        return true;
    }
    if bytes[index] != b'p' {
        return false;
    }
    // The partition number after the `p`.
    let part = index + 1;
    index = part;
    while index < bytes.len() && matches!(bytes[index], b'0'..=b'9') {
        index += 1;
    }
    index > part && index == bytes.len()
}
