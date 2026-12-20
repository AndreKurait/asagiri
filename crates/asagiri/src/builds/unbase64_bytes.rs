//! Standard base64 as buildx prints it, padding optional: every byte that is
//! not one of the 64 digits (`=`, line breaks, spaces) is skipped, and the
//! bits left over after the last whole byte are dropped.

pub(super) fn unbase64_bytes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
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
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}
