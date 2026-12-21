//! A path inside the container as the page gives it, read over its bytes as
//! `Path::components` reads it on Linux and macOS once the leading `/`s are
//! dropped: empty and `.` components are skipped, while a `..` anywhere or a
//! `.` first (the current directory, which `components` keeps) is refused
//! with `None`. The result is `/` and the kept components joined by `/`.

pub(super) fn container_path_bytes(path: &[u8]) -> Option<Vec<u8>> {
    let mut start = 0;
    while start < path.len() && path[start] == b'/' {
        start += 1;
    }
    if start < path.len() && path[start] == b'.' && (start + 1 == path.len() || path[start + 1] == b'/') {
        return None;
    }
    let mut out = Vec::new();
    while start < path.len() {
        let mut end = start;
        while end < path.len() && path[end] != b'/' {
            end += 1;
        }
        let len = end - start;
        if len == 2 && path[start] == b'.' && path[start + 1] == b'.' {
            return None;
        }
        if len > 1 || (len == 1 && path[start] != b'.') {
            out.push(b'/');
            out.extend_from_slice(&path[start..end]);
        }
        if end == path.len() {
            break;
        }
        start = end + 1;
    }
    if out.is_empty() {
        out.push(b'/');
    }
    Some(out)
}
