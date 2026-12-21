//! Whether a volume `Subpath` stays within the volume, checked again in the
//! guest as defense in depth for the daemon's `filepath.IsLocal` rules plus
//! the separator and wire control-character guards: nonempty, relative (no
//! leading `/`), no backslash, NUL, tab, LF or CR, and read as `/`-separated
//! segments from the volume root (an empty or `.` segment stays, `..` goes up
//! one, any other goes down one) never going above the root. So `a/../b`,
//! `..hidden` and `.` are within; `..`, `../x` and `a/../..` are not.

pub(super) fn subpath_within(subpath: &[u8]) -> bool {
    if subpath.is_empty() || subpath[0] == b'/' {
        return false;
    }
    let mut index = 0usize;
    while index < subpath.len() {
        if matches!(subpath[index], b'\\' | 0 | b'\t' | b'\n' | b'\r') {
            return false;
        }
        index += 1;
    }
    let mut depth = 0usize;
    let mut start = 0usize;
    loop {
        // The segment from `start` to the next `/` or the end.
        let mut end = start;
        while end < subpath.len() && subpath[end] != b'/' {
            end += 1;
        }
        let len = end - start;
        let stays = len == 0 || (len == 1 && subpath[start] == b'.');
        if len == 2 && subpath[start] == b'.' && subpath[start + 1] == b'.' {
            if depth == 0 {
                return false;
            }
            depth -= 1;
        } else if !stays {
            depth += 1;
        }
        if end == subpath.len() {
            return true;
        }
        start = end + 1;
    }
}
