//! The `SUDO_UID` value as `str::parse::<u32>` reads it (one optional
//! leading `+`, then decimal digits that fit a u32), taken only when it is
//! neither root (0) nor u32::MAX (the "no user" id).

// The pinned Verus has no is_ascii_digit, so the digit test is a byte range.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn sudo_uid_value(raw: &[u8]) -> Option<u32> {
    let start = if !raw.is_empty() && raw[0] == b'+' { 1 } else { 0 };
    if start == raw.len() {
        return None;
    }
    let mut uid = 0u32;
    let mut index = start;
    while index < raw.len() {
        let byte = raw[index];
        if !matches!(byte, b'0'..=b'9') {
            // A second sign, a space or a letter anywhere refuses the value.
            return None;
        }
        let next = uid as u64 * 10 + (byte - b'0') as u64;
        if next > u32::MAX as u64 {
            // A later digit cannot bring the value back into range.
            return None;
        }
        uid = next as u32;
        index += 1;
    }
    if uid == 0 || uid == u32::MAX {
        return None;
    }
    Some(uid)
}
