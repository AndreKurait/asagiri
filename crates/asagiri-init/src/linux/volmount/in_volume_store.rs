//! The path gate of a driver-option volume mount: the mount point must stay
//! lexically below the volume store and must not carry a byte that would
//! forge a field or a line in the tab-separated mount wire format.

/// Whether `path` starts with the volume store `/var/lib/asagiri/volumes/`
/// followed by an ASCII letter or digit (nothing outside it, and not the store
/// root itself, is ever mounted over; the daemon sends `<name>/_data` and its
/// `valid_name` starts every name that way), has no `/`-separated component
/// equal to `..`, and holds no TAB, LF, CR or NUL byte. Symlinks are not resolved.
// The pinned Verus has no is_ascii_alphanumeric, so the ranges are a pattern.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn in_volume_store(path: &str) -> bool {
    let bytes = path.as_bytes();
    let root = "/var/lib/asagiri/volumes/".as_bytes();
    if bytes.len() < root.len() {
        return false;
    }
    let mut index = 0;
    while index < root.len() {
        if bytes[index] != root[index] {
            return false;
        }
        index += 1;
    }
    if bytes.len() == root.len() || !matches!(bytes[root.len()], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') {
        return false;
    }
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if matches!(byte, b'\t' | b'\n' | b'\r' | 0) {
            return false;
        }
        if byte == b'/' {
            if at - start == 2 && bytes[start] == b'.' && bytes[start + 1] == b'.' {
                return false;
            }
            start = at + 1;
        }
        at += 1;
    }
    bytes.len() - start != 2 || bytes[start] != b'.' || bytes[start + 1] != b'.'
}
