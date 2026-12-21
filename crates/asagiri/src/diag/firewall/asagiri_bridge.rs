//! Whether a link name is one of Asagiri's bridges: `asagiri` and one or more
//! ASCII digits, shorter than 16 bytes (IFNAMSIZ with its NUL), so the name is
//! safe to paste into a suggested firewall command.

/// `asagiri`, byte by byte.
#[allow(clippy::byte_char_slices)]
const PREFIX: [u8; 7] = [b'a', b's', b'a', b'g', b'i', b'r', b'i'];

// The digit range stays a pattern: the pinned Verus has no is_ascii_digit.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn asagiri_bridge(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() <= PREFIX.len() || bytes.len() >= 16 {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        let ok = if i < PREFIX.len() { bytes[i] == PREFIX[i] } else { matches!(bytes[i], b'0'..=b'9') };
        if !ok {
            return false;
        }
        i += 1;
    }
    true
}
