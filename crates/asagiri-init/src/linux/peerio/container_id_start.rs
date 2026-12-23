//! Where a cgroup path names an Asagiri container: `path` (one
//! `/proc/<pid>/cgroup` `0::` entry, trailing whitespace already trimmed)
//! must be `prefix` without its trailing slashes, then `/`, then a segment
//! of exactly 64 ASCII hex digits that ends at the next `/` or at the end.
//! The result is the index where that id starts; a `asagiri/<id>` anywhere
//! else (a sibling such as `<prefix>x`, a deeper copy in a user's delegated
//! subtree) names none.

// The hex test stays a byte match so the prover sees every accepted byte.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn container_id_start(path: &[u8], prefix: &[u8]) -> Option<usize> {
    let mut len = prefix.len();
    while len > 0 && prefix[len - 1] == b'/' {
        len -= 1;
    }
    if path.len() <= len || path[len] != b'/' {
        return None;
    }
    let mut index = 0;
    while index < len {
        if path[index] != prefix[index] {
            return None;
        }
        index += 1;
    }
    let start = len + 1;
    let mut end = start;
    while end < path.len() && path[end] != b'/' {
        if !matches!(path[end], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            return None;
        }
        end += 1;
    }
    if end - start == 64 { Some(start) } else { None }
}
