//! The rule for a CDI kind's vendor or class (`<vendor>/<class>`): 1 to 128
//! bytes, an ASCII letter first, an ASCII letter or digit last, and only
//! letters, digits, `.`, `_` and `-`. The Verus contract uses this body.

// The prover has no u8::is_ascii_alphanumeric, so the byte ranges are spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn vendor_or_class_ok(s: &[u8]) -> bool {
    if s.is_empty() || s.len() > 128 {
        return false;
    }
    if !matches!(s[0], b'a'..=b'z' | b'A'..=b'Z') || !matches!(s[s.len() - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') {
        return false;
    }
    let mut index = 0;
    while index < s.len() {
        if !matches!(s[index], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
