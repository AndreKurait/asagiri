//! `major:minor` as `str::split_once(':')` and `u32::from_str` read it, over
//! bytes: proved for every input by
//! proofs/init-devsync-parse-major-minor-bytes.rs.

/// Parses `major:minor` (already trimmed): split at the first `:`, then on
/// each side what `u32::from_str` takes, one optional `+` and one or more
/// ASCII digits whose value fits `u32`.
// The pinned Verus has no is_ascii_digit, so the digit range is a pattern.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn parse_major_minor_bytes(text: &[u8]) -> Option<(u32, u32)> {
    let mut colon = 0;
    while colon < text.len() && text[colon] != b':' {
        colon += 1;
    }
    if colon == text.len() {
        return None;
    }
    // The major number, before the first ':'.
    let mut index = 0;
    if index < colon && text[index] == b'+' {
        index += 1;
    }
    if index == colon {
        return None;
    }
    let mut major: u32 = 0;
    while index < colon {
        if !matches!(text[index], b'0'..=b'9') {
            return None;
        }
        major = major.checked_mul(10)?.checked_add((text[index] - b'0') as u32)?;
        index += 1;
    }
    // The minor number, the rest after the first ':'.
    index = colon + 1;
    if index < text.len() && text[index] == b'+' {
        index += 1;
    }
    if index == text.len() {
        return None;
    }
    let mut minor: u32 = 0;
    while index < text.len() {
        if !matches!(text[index], b'0'..=b'9') {
            return None;
        }
        minor = minor.checked_mul(10)?.checked_add((text[index] - b'0') as u32)?;
        index += 1;
    }
    Some((major, minor))
}
