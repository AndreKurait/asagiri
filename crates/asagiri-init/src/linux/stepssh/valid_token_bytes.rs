//! A step token as the host makes one, on its bytes: exactly 32 hex digits
//! of either case, so it can add nothing to the `<token>\n` handshake.

pub(super) fn valid_token_bytes(t: &[u8]) -> bool {
    if t.len() != 32 {
        return false;
    }
    let mut index = 0usize;
    while index < t.len() {
        if !matches!(t[index], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            return false;
        }
        index += 1;
    }
    true
}
