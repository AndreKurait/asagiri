//! Whether a digest is `sha256:` and exactly 64 hex digits of either case:
//! the only form whose hex part may name a file in the store.

pub(super) fn is_sha256_digest(d: &[u8]) -> bool {
    if d.len() != 71
        || d[0] != b's' || d[1] != b'h' || d[2] != b'a' || d[3] != b'2' || d[4] != b'5' || d[5] != b'6' || d[6] != b':'
    {
        return false;
    }
    let mut index = 7;
    while index < d.len() {
        match d[index] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => index += 1,
            _ => return false,
        }
    }
    true
}
