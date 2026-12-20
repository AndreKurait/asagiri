//! How much of a cgroup v2 path to keep: `None` unless it starts with `/`,
//! otherwise its length without trailing `/`s, but at least the leading `/`
//! (so a path of slashes alone is `/`).

pub(super) fn cgroup_path_len(path: &[u8]) -> Option<usize> {
    if path.is_empty() || path[0] != b'/' {
        return None;
    }
    let mut len = path.len();
    while len > 1 && path[len - 1] == b'/' {
        len -= 1;
    }
    Some(len)
}
