//! Whether a trimmed marker line is an uncompressed layer diff ID:
//! `sha256:` and then exactly 64 lowercase hex digits. The byte loop is
//! `strip_prefix("sha256:")`, the length test and
//! `bytes().all(lowercase hex)` written out, so the proof sees them.

pub(super) fn is_recorded_diff_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 71
        || bytes[0] != b's'
        || bytes[1] != b'h'
        || bytes[2] != b'a'
        || bytes[3] != b'2'
        || bytes[4] != b'5'
        || bytes[5] != b'6'
        || bytes[6] != b':'
    {
        return false;
    }
    let mut index = 7;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        index += 1;
    }
    true
}
