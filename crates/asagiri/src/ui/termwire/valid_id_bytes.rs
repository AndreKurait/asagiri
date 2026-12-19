//! A terminal session's name from the page, read over its bytes: 1 to 16
//! ASCII letters and digits.

pub(super) fn valid_id_bytes(id: &[u8]) -> bool {
    if id.is_empty() || id.len() > 16 {
        return false;
    }
    let mut index = 0usize;
    while index < id.len() {
        if !matches!(id[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
            return false;
        }
        index += 1;
    }
    true
}
