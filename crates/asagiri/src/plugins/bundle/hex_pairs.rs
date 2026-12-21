//! Hex text (a signing key, a public key, a signature) read as bytes: two
//! digits per byte, high one first, either letter case.

/// None when a byte is not a hex digit or the last digit has no pair.
pub(super) fn hex_pairs(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0usize;
    while index < bytes.len() {
        if index + 1 == bytes.len() {
            return None;
        }
        let hi = match bytes[index] {
            b'0'..=b'9' => bytes[index] - b'0',
            b'a'..=b'f' => bytes[index] - b'a' + 10,
            b'A'..=b'F' => bytes[index] - b'A' + 10,
            _ => return None,
        };
        let lo = match bytes[index + 1] {
            b'0'..=b'9' => bytes[index + 1] - b'0',
            b'a'..=b'f' => bytes[index + 1] - b'a' + 10,
            b'A'..=b'F' => bytes[index + 1] - b'A' + 10,
            _ => return None,
        };
        out.push((hi << 4) | lo);
        index += 2;
    }
    Some(out)
}
