//! A team's short name as the Share server spells it: 1 to 64 bytes, each a
//! lower-case ASCII letter, a digit, `-`, `_` or `.`. A slug from the server is
//! used only when it is one. proofs/asagiri-share-valid-slug.rs verifies this
//! exact function with Verus.

pub(super) fn valid_slug(s: &[u8]) -> bool {
    if s.is_empty() || s.len() > 64 {
        return false;
    }
    let mut i = 0;
    while i < s.len() {
        if !matches!(s[i], b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.') {
            return false;
        }
        i += 1;
    }
    true
}
