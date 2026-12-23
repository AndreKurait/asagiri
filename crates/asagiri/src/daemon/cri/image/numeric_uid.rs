//! The numeric uid an image's user field names, as the CRI reports it: ASCII
//! digits only (leading zeroes allowed) with a value below `u32::MAX`. Signs,
//! other characters and out-of-range values are not a numeric uid
//! (CVE-2024-40635 / CVE-2026-46680). The Verus contract uses this body.

pub(super) fn numeric_uid(field: &[u8]) -> Option<u32> {
    if field.is_empty() {
        return None;
    }
    let mut value = 0u64;
    let mut index = 0usize;
    while index < field.len() {
        let byte = field[index];
        let digit = match byte {
            b'0'..=b'9' => (byte - b'0') as u64,
            _ => {
                // Not a digit: a name, or a signed number.
                return None;
            },
        };
        value = value * 10 + digit;
        if value >= u32::MAX as u64 {
            // More digits never make the value smaller.
            return None;
        }
        index += 1;
    }
    Some(value as u32)
}
