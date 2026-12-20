//! Bytes as lowercase hex text, two digits each, high digit first (what
//! `format!("{x:02x}")` gives for each byte). Proved for every byte slice by
//! proofs/asagiri-engine-hex-lower.rs.

pub(super) fn hex_lower(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut index = 0usize;
    while index < b.len() {
        let high = b[index] >> 4;
        let low = b[index] & 15;
        out.push(if high < 10 { b'0' + high } else { b'a' + high - 10 });
        out.push(if low < 10 { b'0' + low } else { b'a' + low - 10 });
        index += 1;
    }
    out
}
