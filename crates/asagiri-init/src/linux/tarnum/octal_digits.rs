//! An octal number as `u64::from_str_radix(text, 8)` reads it: an optional
//! `+`, then one or more digits `0` to `7`, whose value must fit a u64.

// The prover reads two comparisons, not a range's contains.
#[allow(clippy::manual_range_contains)]
pub(super) fn octal_digits(text: &[u8]) -> Option<u64> {
    let mut i = 0;
    if !text.is_empty() && text[0] == b'+' {
        i = 1;
    }
    if i == text.len() {
        return None;
    }
    let mut value: u64 = 0;
    while i < text.len() {
        if text[i] < b'0' || text[i] > b'7' {
            return None;
        }
        // Too large for a u64 is no number, as from_str_radix says.
        value = value.checked_mul(8)?.checked_add((text[i] - b'0') as u64)?;
        i += 1;
    }
    Some(value)
}
