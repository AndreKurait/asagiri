//! The 6-bit value of one standard base64 digit (A-Z a-z 0-9 + /), and none
//! for every other byte, the padding `=` included.
//! proofs/asagiri-share-decode-base64-strict.rs verifies this exact function
//! with Verus.

pub(super) fn base64_value(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
