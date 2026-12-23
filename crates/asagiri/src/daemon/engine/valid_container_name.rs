//! Docker's container-name rule: `[a-zA-Z0-9][a-zA-Z0-9_.-]*`. A name is a
//! DNS label on user networks and part of `<name>.asagiri.localhost`, so it
//! must not carry spaces, slashes or control characters, nor start with a
//! dot, dash or underscore. Proved for every string by
//! proofs/asagiri-engine-valid-container-name.rs.

// The prover needs the ASCII ranges as patterns, not `is_ascii_alphanumeric`.
#[allow(clippy::manual_is_ascii_check)]
pub(crate) fn valid_container_name(n: &str) -> bool {
    let bytes = n.as_bytes();
    if bytes.is_empty() || !matches!(bytes[0], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
        return false;
    }
    let mut index = 1;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
