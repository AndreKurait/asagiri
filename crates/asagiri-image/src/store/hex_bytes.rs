//! Bytes as lowercase hex text, two digits per byte, high half first: the
//! form of every `sha256:<hex>` digest the store writes.

pub(super) fn hex_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len().saturating_mul(2));
    let mut index = 0usize;
    while index < bytes.len() {
        let b = bytes[index];
        let high = b >> 4;
        let low = b & 15;
        out.push(if high < 10 { b'0' + high } else { b'a' + high - 10 });
        out.push(if low < 10 { b'0' + low } else { b'a' + low - 10 });
        index += 1;
    }
    out
}
