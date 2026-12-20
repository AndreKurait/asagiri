//! Whether text is a content digest Asagiri accepts: `sha256:` followed by
//! exactly 64 lowercase hex digits (71 bytes), nothing else. Digests are
//! spliced into cache paths, so this check also keeps separators, dots and
//! every non-ASCII byte out of them.

pub(super) fn is_sha256_digest(s: &[u8]) -> bool {
    if s.len() != 71 || s[0] != b's' || s[1] != b'h' || s[2] != b'a' || s[3] != b'2' || s[4] != b'5' || s[5] != b'6' || s[6] != b':' {
        return false;
    }
    let mut i = 7;
    while i < 71 {
        if !matches!(s[i], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        i += 1;
    }
    true
}
