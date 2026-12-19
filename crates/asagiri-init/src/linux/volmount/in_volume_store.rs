//! The path gate of a driver-option volume mount: the mount point must stay
//! lexically below the volume store and must not carry a byte that would
//! forge a field or a line in the tab-separated mount wire format.

/// Whether `path` starts with the volume store `/var/lib/asagiri/volumes/`
/// (nothing outside it is ever mounted over), has no `/`-separated component equal
/// to `..`, and holds no TAB, LF, CR or NUL byte. Symlinks are not resolved.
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
