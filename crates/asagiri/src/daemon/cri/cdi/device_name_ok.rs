//! The rule for a CDI device name (`<vendor>/<class>=<name>`): 1 to 128
//! bytes, an ASCII letter or digit first, and only letters, digits, `.`,
//! `_`, `-` and `:`. The Verus contract uses this body.

// The prover has no u8::is_ascii_alphanumeric, so the byte ranges are spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn device_name_ok(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 128 {
        return false;
    }
    if !matches!(name[0], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') {
        return false;
    }
    let mut index = 0;
    while index < name.len() {
        if !matches!(name[index], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b':') {
            return false;
        }
        index += 1;
    }
    true
}
