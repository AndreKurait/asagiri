//! Read `ASAGIRI_DISK_GB` as a whole number exactly as `str::parse::<u64>`
//! does: an optional leading `+`, then one or more ASCII digits whose value
//! fits `u64` (leading zeroes allowed). The Verus contract covers this body.

pub(super) fn parse_u64(bytes: &[u8]) -> Option<u64> {
    let mut index = 0usize;
    if !bytes.is_empty() && bytes[0] == b'+' {
        index = 1;
    }
    if index == bytes.len() {
        return None;
    }
    let mut value = 0u64;
    while index < bytes.len() {
        let byte = bytes[index];
        let digit = match byte {
            b'0'..=b'9' => (byte - b'0') as u128,
            _ => {
                // A non-digit rejects the whole value.
                return None;
            },
        };
        let next = value as u128 * 10 + digit;
        if next > u64::MAX as u128 {
            // A later digit cannot bring an overflowing prefix back into range.
            return None;
        }
        value = next as u64;
        index += 1;
    }
    Some(value)
}
