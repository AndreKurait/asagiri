//! Whether one path key (storage.rs's `path_key`) is the other or lies
//! inside it (storage.rs's `is_within`). Proved for every pair of byte
//! strings by proofs/win-storage-key-within.rs.

/// `child` equals `parent`, or starts with `parent` followed by a `/`
/// (or with `parent` itself when it already ends in `/`, as a drive root's
/// `c:/` does). `d:/asagiri2` is not inside `d:/asagiri`.
pub(super) fn key_within(child: &[u8], parent: &[u8]) -> bool {
    let n = parent.len();
    if child.len() < n {
        return false;
    }
    let mut index = 0;
    while index < n {
        if child[index] != parent[index] {
            return false;
        }
        index += 1;
    }
    child.len() == n || (n > 0 && parent[n - 1] == b'/') || child[n] == b'/'
}
