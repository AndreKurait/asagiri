//! The link number a page command names, read over the trimmed id's bytes
//! as `str::parse::<u64>` reads them (one optional `+`, then at least one
//! decimal digit, no overflow), and refused when it is 0: `sharing` numbers
//! links from 1. Proved for every input by proofs/asagiri-ui-link-number.rs.

// The digit test stays a byte range, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn link_number(bytes: &[u8]) -> Option<u64> {
    let start = if !bytes.is_empty() && bytes[0] == b'+' { 1 } else { 0 };
    if start >= bytes.len() {
        return None;
    }
    let mut value = 0u64;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if !matches!(byte, b'0'..=b'9') {
            // Not a digit: parse::<u64> refuses the whole id.
            return None;
        }
        let next = value as u128 * 10 + (byte - b'0') as u128;
        if next > u64::MAX as u128 {
            // Above u64::MAX, and later digits only make it larger.
            return None;
        }
        value = next as u64;
        index += 1;
    }
    if value == 0 {
        None
    } else {
        Some(value)
    }
}
