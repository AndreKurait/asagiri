//! The check on a pipe name before the daemon asks asagiri-win to open it.

/// The longest pipe name accepted (Windows' own limit is 256 characters).
pub const MAX_NAME: usize = 256;

/// `\\.\pipe\` in lower case.
#[allow(clippy::byte_char_slices)]
const LOWER: [u8; 9] = [b'\\', b'\\', b'.', b'\\', b'p', b'i', b'p', b'e', b'\\'];

/// `\\.\PIPE\`: each byte of the prefix may be in either case.
#[allow(clippy::byte_char_slices)]
const UPPER: [u8; 9] = [b'\\', b'\\', b'.', b'\\', b'P', b'I', b'P', b'E', b'\\'];

/// Whether `name` is a local named pipe's name: `\\.\pipe\` in any case,
/// then a plain rest (no line breaks, no NUL, not empty), at most
/// `MAX_NAME` bytes in all.
pub(super) fn valid_name_bytes(name: &[u8]) -> bool {
    if name.len() <= LOWER.len() || name.len() > MAX_NAME {
        return false;
    }
    let mut index = 0;
    while index < name.len() {
        let b = name[index];
        if b == b'\n' || b == b'\r' || b == 0 {
            return false;
        }
        if index < LOWER.len() && b != LOWER[index] && b != UPPER[index] {
            return false;
        }
        index += 1;
    }
    true
}
