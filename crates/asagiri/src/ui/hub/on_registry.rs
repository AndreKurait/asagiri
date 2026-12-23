//! Whether an image name starts with a registry's host, read over its bytes:
//! the part before the first `/` holds a `.` or a `:`, or is `localhost`.

/// The one host without a dot or a colon that is still taken as a registry.
#[allow(clippy::byte_char_slices)]
const LOCALHOST: [u8; 9] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't'];

/// Whether `name` starts with a registry's host, as `ghcr.io/o/r` does,
/// rather than naming a Docker Hub repository.
pub(super) fn on_registry(name: &str) -> bool {
    let bytes = name.as_bytes();
    // A `.` or a `:` so far, and whether the bytes so far begin `localhost`.
    let mut host_mark = false;
    let mut localhost = true;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'/' {
            return host_mark || (localhost && index == LOCALHOST.len());
        }
        host_mark = host_mark || byte == b'.' || byte == b':';
        localhost = localhost && index < LOCALHOST.len() && byte == LOCALHOST[index];
        index += 1;
    }
    false
}
