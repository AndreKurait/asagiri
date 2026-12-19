//! Whether a digest is spelled `sha256:` and exactly 64 lowercase hex
//! digits, the only form turned into a blob path or kept as a diff_id.

pub(super) fn lowercase_sha256_bytes(s: &[u8]) -> bool {
    if s.len() != 71 {
        return false;
    }
    if s[0] != b's' || s[1] != b'h' || s[2] != b'a' || s[3] != b'2' || s[4] != b'5' || s[5] != b'6' || s[6] != b':' {
        return false;
    }
    let mut index = 7;
    while index < s.len() {
        if !matches!(s[index], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        index += 1;
    }
    true
}
