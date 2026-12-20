//! Whether a build id may name a record: 1 to 64 ASCII letters or digits, so
//! an accepted id is always a safe file stem (no `/`, `.`, `_`, NUL or
//! non-ASCII byte, and never `_index`). The byte loop is
//! `bytes().all(is_ascii_alphanumeric)` written out, so the proof sees it.
//! Proved for every string by proofs/asagiri-nativebuild-valid-build-id.rs.

pub fn valid_build_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => index += 1,
            _ => return false,
        }
    }
    true
}
