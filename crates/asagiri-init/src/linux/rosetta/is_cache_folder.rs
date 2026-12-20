//! Whether a layer path is Rosetta's folder `<home>/.cache/rosetta`.

/// `/.cache/rosetta`: the folder's name and the slash before it.
const SUFFIX: [u8; 15] = [b'/', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];

/// A path (relative, no leading `/`) Rosetta names `<home>/.cache/rosetta`:
/// `.cache/rosetta` itself or any path ending in `/.cache/rosetta`.
pub fn is_cache_folder(rel: &[u8]) -> bool {
    if rel.len() < 14 {
        return false;
    }
    let start = rel.len() - 14;
    if start > 0 && rel[start - 1] != b'/' {
        return false;
    }
    let mut index = 0usize;
    while index < 14 {
        if rel[start + index] != SUFFIX[1 + index] {
            return false;
        }
        index += 1;
    }
    true
}
