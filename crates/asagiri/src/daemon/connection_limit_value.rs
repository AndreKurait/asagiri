//! The `ASAGIRI_MAX_CONNECTIONS` value: decimal digits naming 1 to 4096
//! (leading zeros allowed), or 2048 when the variable is not set.

/// The limit when `ASAGIRI_MAX_CONNECTIONS` is not set.
const DEFAULT_CONNECTIONS: usize = 2048;

/// The largest limit taken.
const MAX_CONNECTIONS: usize = 4096;

// The pinned Verus has no is_ascii_digit, so the digit test is a byte range.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn connection_limit_value(value: Option<&[u8]>) -> Option<usize> {
    let digits = match value {
        Some(digits) => digits,
        None => return Some(DEFAULT_CONNECTIONS),
    };
    let mut limit = 0usize;
    let mut index = 0usize;
    while index < digits.len() {
        let byte = digits[index];
        if !matches!(byte, b'0'..=b'9') {
            // A sign, a space or a letter anywhere refuses the value.
            return None;
        }
        limit = limit * 10 + (byte - b'0') as usize;
        if limit > MAX_CONNECTIONS {
            // A later digit cannot bring the value back into range.
            return None;
        }
        index += 1;
    }
    if limit == 0 {
        return None;
    }
    Some(limit)
}
