//! Whether the 33 bytes a guest connection starts with are a step token:
//! 32 ASCII hex digits (either case) and `\n`. The digits are ASCII, so
//! they are the token's text exactly.

// Verus has no specification of u8::is_ascii_hexdigit; the byte ranges say the same.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn token_ok(b: &[u8; 33]) -> bool {
    if b[32] != b'\n' {
        return false;
    }
    let mut index = 0;
    while index < 32 {
        if !matches!(b[index], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            return false;
        }
        index += 1;
    }
    true
}
