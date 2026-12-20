//! Percent-decoding of request paths and query keys and values, on bytes.

/// Decodes each `%XY` with two hex digits (either case) into that byte and,
/// in form mode, each `+` into a space. Every other byte is copied, a `%`
/// without two hex digits after it included, and a decoded byte is never
/// decoded again.
pub(super) fn percent_decode_bytes(b: &[u8], form: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        let mut byte = b[i];
        let mut step = 1usize;
        if byte == b'+' && form {
            byte = b' ';
        } else if byte == b'%' && b.len() - i > 2 {
            let high = match b[i + 1] {
                d @ b'0'..=b'9' => d - b'0',
                d @ b'a'..=b'f' => d - b'a' + 10,
                d @ b'A'..=b'F' => d - b'A' + 10,
                _ => 16,
            };
            let low = match b[i + 2] {
                d @ b'0'..=b'9' => d - b'0',
                d @ b'a'..=b'f' => d - b'a' + 10,
                d @ b'A'..=b'F' => d - b'A' + 10,
                _ => 16,
            };
            if high < 16 && low < 16 {
                byte = (high << 4) | low;
                step = 3;
            }
        }
        out.push(byte);
        i += step;
    }
    out
}
