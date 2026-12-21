//! How many leading bytes of a bind spec or source hold a colon that is not
//! a separator: `C:` and `\\?\C:` (moby's Windows parser allows both, and
//! also `//?/C:`), when `\` or `/` follows the colon. The result is 0, 2
//! or 6; when it is not 0 the two bytes before it are an ASCII letter and
//! `:`, so `spec[result..]` always starts on a char boundary.

// Verus has no specification of u8::is_ascii_alphabetic; the byte ranges say the same.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn drive_prefix(spec: &str) -> usize {
    let b = spec.as_bytes();
    let long = if b.len() >= 4 && b[2] == b'?' && ((b[0] == b'\\' && b[1] == b'\\' && b[3] == b'\\') || (b[0] == b'/' && b[1] == b'/' && b[3] == b'/')) { 4 } else { 0 };
    if b.len() >= long + 3 && matches!(b[long], b'A'..=b'Z' | b'a'..=b'z') && b[long + 1] == b':' && (b[long + 2] == b'\\' || b[long + 2] == b'/') { long + 2 } else { 0 }
}
