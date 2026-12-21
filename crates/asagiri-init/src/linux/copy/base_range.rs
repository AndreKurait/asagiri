//! Where the last component of a path lies, as Docker names it: trailing
//! slashes aside, the bytes after the last remaining slash, so "." and ".."
//! are kept; nothing when the path has no byte but slashes (the root, or
//! empty). Proved for every byte string by proofs/init-copy-base-range.rs.

pub(super) fn base_range(path: &[u8]) -> Option<(usize, usize)> {
    let mut end = path.len();
    while end > 0 && path[end - 1] == b'/' {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && path[start - 1] != b'/' {
        start -= 1;
    }
    if start < end { Some((start, end)) } else { None }
}
