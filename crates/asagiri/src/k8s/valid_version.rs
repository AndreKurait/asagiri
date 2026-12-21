//! A k3s image tag for `rancher/k3s:<tag>`: 1..=128 ASCII letters, digits,
//! `.`, `_` or `-`, starting with a letter or digit, with no `..`, and not
//! `default` in any ASCII case (that word resets the version). So no spaces,
//! slashes, `@`, `:`, or control characters. Read over the bytes so the
//! proof can see every step.

/// The reset word, in lowercase.
#[allow(clippy::byte_char_slices)]
const RESET: [u8; 7] = [b'd', b'e', b'f', b'a', b'u', b'l', b't'];

pub(super) fn valid_version(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return false;
    }
    if !matches!(bytes[0], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
        return false;
    }
    let mut reset = bytes.len() == RESET.len();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if !matches!(byte, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'.' | b'_' | b'-') {
            return false;
        }
        if byte == b'.' && index > 0 && bytes[index - 1] == b'.' {
            return false;
        }
        if reset {
            let lower = match byte {
                b'A'..=b'Z' => byte + 32,
                _ => byte,
            };
            reset = lower == RESET[index];
        }
        index += 1;
    }
    !reset
}
