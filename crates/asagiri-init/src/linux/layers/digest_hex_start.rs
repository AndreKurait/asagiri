//! Where a layer digest's hex starts: what `layers::hex` returns, so the name
//! of a layer folder can never leave the store.

/// The byte offset of the 64 hex digits in `digest`: 7 after one leading
/// `sha256:`, else 0, or `None` unless exactly 64 ASCII hex digits (either
/// case) follow. The byte loop is `strip_prefix("sha256:")` and
/// `bytes().all(is_ascii_hexdigit)` written out, so the proof sees them.
pub(super) fn digest_hex_start(digest: &str) -> Option<usize> {
    let bytes = digest.as_bytes();
    let start = if bytes.len() >= 7
        && bytes[0] == b's'
        && bytes[1] == b'h'
        && bytes[2] == b'a'
        && bytes[3] == b'2'
        && bytes[4] == b'5'
        && bytes[5] == b'6'
        && bytes[6] == b':'
    {
        7
    } else {
        0
    };
    if bytes.len() - start != 64 {
        return None;
    }
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => index += 1,
            _ => return None,
        }
    }
    Some(start)
}
