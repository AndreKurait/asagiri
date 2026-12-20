//! The text of a SHA-256 digest as a layer's diff ID: what `hex_lower`
//! returns, in bytes.

/// `sha256:`, then two lowercase hex digits per input byte, the high four
/// bits first.
pub(super) fn sha256_hex(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len().saturating_mul(2).saturating_add(7));
    out.push(b's');
    out.push(b'h');
    out.push(b'a');
    out.push(b'2');
    out.push(b'5');
    out.push(b'6');
    out.push(b':');
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let high = byte >> 4;
        let low = byte & 0xf;
        out.push(if high < 10 { b'0' + high } else { b'a' + (high - 10) });
        out.push(if low < 10 { b'0' + low } else { b'a' + (low - 10) });
        index += 1;
    }
    out
}
