//! Lower-case hexadecimal of a byte string (ingest.rs `hex`): the digest in
//! `sha256:<hex>` and the ingest file name. Proved for every input by
//! proofs/asagiri-ingest-hex-digits.rs.

/// Two ASCII digits per byte, high nibble first, `0`-`9` then `a`-`f`.
pub(super) fn hex_digits(b: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < b.len() {
        let high = b[index] >> 4;
        let low = b[index] & 0x0f;
        out.push(if high < 10 { b'0' + high } else { b'a' + (high - 10) });
        out.push(if low < 10 { b'0' + low } else { b'a' + (low - 10) });
        index += 1;
    }
    out
}
