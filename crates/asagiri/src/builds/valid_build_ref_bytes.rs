//! Whether a builder name and build id may be passed to `docker buildx
//! history`: the builder is non-empty and cannot be read as a flag, and the
//! id is non-empty ASCII letters and digits only.

#[allow(clippy::manual_is_ascii_check)]
pub(super) fn valid_build_ref_bytes(builder: &[u8], id: &[u8]) -> bool {
    if builder.is_empty() || builder[0] == b'-' || id.is_empty() {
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
