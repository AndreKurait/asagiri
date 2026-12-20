//! The shape of a SHA-256 digest an update feed names: 64 ASCII hex digits
//! of either case (update.rs's `valid_sha256_hex`, which trims first).

pub(super) fn sha256_hex_digits(s: &[u8]) -> bool {
    if s.len() != 64 {
        return false;
    }
    let mut index = 0usize;
    while index < s.len() {
        match s[index] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => {}
            _ => return false,
        }
        index += 1;
    }
    true
}
