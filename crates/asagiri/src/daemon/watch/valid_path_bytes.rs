//! Whether a Mac path may be sent to the guest as one `OP\tPATH` line.
//!
//! The guest's raiser (crates/asagiri-init/src/linux/fsnotify.rs) drops any
//! line whose path holds a newline, a carriage return or a NUL, has a `..`
//! component, or is 4096 bytes or longer; the host refuses the same paths so
//! a file name can never add a line or climb out of a bind source.

/// A guest path must be shorter than this many bytes.
pub(super) const GUEST_PATH_LIMIT: usize = 4096;

/// `path` (a Mac path, as bytes) is absolute, holds no `\n`, `\r` or NUL, has
/// no `..` component, and is still below [`GUEST_PATH_LIMIT`] once
/// `prefix_len` bytes (the guest mount point) are put before it.
pub(super) fn valid_path_bytes(path: &[u8], prefix_len: usize) -> bool {
    if path.is_empty() || path[0] != b'/' {
        return false;
    }
    if prefix_len >= GUEST_PATH_LIMIT || path.len() >= GUEST_PATH_LIMIT - prefix_len {
        return false;
    }
    // Where the component being read began (just after a '/').
    let mut start = 0usize;
    let mut index = 0usize;
    while index < path.len() {
        let byte = path[index];
        if byte == b'\n' || byte == b'\r' || byte == 0 {
            // It would end the guest's line early.
            return false;
        }
        if byte == b'/' {
            if index - start == 2 && path[start] == b'.' && path[start + 1] == b'.' {
                // A `..` component would climb out of the bind source.
                return false;
            }
            start = index + 1;
        }
        index += 1;
    }
    // The last component, which no '/' ends.
    !(index - start == 2 && path[start] == b'.' && path[start + 1] == b'.')
}
