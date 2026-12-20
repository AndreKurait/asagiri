//! Whether a layer path is `<home>/.cache`, the folder above Rosetta's.

/// `/.cache`: the folder's name and the slash before it.
const SUFFIX: [u8; 7] = [b'/', b'.', b'c', b'a', b'c', b'h', b'e'];

/// `<home>/.cache`, the folder above one: `.cache` itself or any path
/// ending in `/.cache`.
pub fn is_cache_parent(rel: &[u8]) -> bool {
    if rel.len() < 6 {
        return false;
    }
    let start = rel.len() - 6;
    if start > 0 && rel[start - 1] != b'/' {
        return false;
    }
    let mut index = 0usize;
    while index < 6 {
        if rel[start + index] != SUFFIX[1 + index] {
            return false;
        }
        index += 1;
    }
    true
}
