//! The pod identifier check that keeps a pod id usable as one path component
//! under `/run/asagiri-keeper/`.

/// Whether `id` is a valid 64-character hex pod identifier.
pub fn is_valid_pod_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 64 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => index += 1,
            _ => return false,
        }
    }
    true
}
