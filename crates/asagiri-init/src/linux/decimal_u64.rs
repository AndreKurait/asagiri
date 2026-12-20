//! A count in /proc/vmstat, read as `str::parse::<u64>` reads it.

/// `str::parse::<u64>().ok()` on these bytes, written out so the proof sees
/// it: one optional leading `+`, then at least one ASCII decimal digit and
/// nothing else; `None` when the value does not fit in a `u64`.
// The digit test stays a byte range, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn decimal_u64(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    // A `+` alone is not a number; before digits it is skipped.
    let mut index = if bytes.len() > 1 && bytes[0] == b'+' { 1 } else { 0 };
    let mut value = 0u64;
    while index < bytes.len() {
        let byte = bytes[index];
        if !matches!(byte, b'0'..=b'9') {
            // A non-digit anywhere refuses the number.
            return None;
        }
        let next = value as u128 * 10 + (byte - b'0') as u128;
        if next > u64::MAX as u128 {
            // A later digit cannot make an overflowing prefix representable.
            return None;
        }
        value = next as u64;
        index += 1;
    }
    Some(value)
}
