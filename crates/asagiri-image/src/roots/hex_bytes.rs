//! A certificate's DER as lowercase hex text, two digits per byte, high half
//! first: the form a Windows host sends its roots to the engine in.

pub(super) fn hex_bytes(der: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(der.len().saturating_mul(2));
    let mut index = 0usize;
    while index < der.len() {
        let b = der[index];
        let high = b >> 4;
        let low = b & 15;
        out.push(if high < 10 { b'0' + high } else { b'a' + high - 10 });
        out.push(if low < 10 { b'0' + low } else { b'a' + low - 10 });
        index += 1;
    }
    out
}
