//! Whether a device location from a helper request may be passed to
//! `asagiri usb serve` (run as root): `0x` and 1 to 8 ASCII hex digits, so it
//! cannot be read as a flag or carry anything else.

// The prover reads a byte range; it has no model of `is_ascii_hexdigit`.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn valid_location(location: &[u8]) -> bool {
    if location.len() < 3 || location.len() > 10 || location[0] != b'0' || location[1] != b'x' {
        return false;
    }
    let mut index = 2usize;
    while index < location.len() {
        if !matches!(location[index], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            return false;
        }
        index += 1;
    }
    true
}
