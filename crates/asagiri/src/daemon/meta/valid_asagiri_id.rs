//! The shape of Asagiri's own snapshot ids (meta.rs). Proved for every input
//! by proofs/asagiri-meta-valid-asagiri-id.rs.

/// Asagiri's own snapshot id: 64 lower-case hex digits, safe in any path.
pub fn valid_asagiri_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 64 {
        return false;
    }
    let mut index = 0usize;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        index += 1;
    }
    true
}
