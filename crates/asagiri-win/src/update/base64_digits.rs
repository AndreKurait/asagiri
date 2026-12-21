//! The bytes of base64 text whose padding is already cut off, as a feed's
//! detached signature carries them: every byte must be a digit of the
//! standard (`+`, `/`) or the URL-safe (`-`, `_`) alphabet, the digits' 6-bit
//! values are packed high bit first, and the bits left over after the last
//! whole byte are dropped. Empty text gives nothing.

pub(super) fn base64_digits_bytes(s: &[u8]) -> Option<Vec<u8>> {
    if s.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 2);
    let mut acc = 0u32;
    let mut bits = 0u32;
    let mut index = 0usize;
    while index < s.len() {
        let c = s[index];
        index += 1;
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
