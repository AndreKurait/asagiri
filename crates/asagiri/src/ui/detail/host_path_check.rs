//! Whether a container name and a path inside it, as the page gives them,
//! name a file under the container's folder on the host, read over their
//! bytes: the name is nonempty, has no `/` and does not start with `.`, and
//! the path, once its leading `/`s are dropped, has only plain components
//! as `Path::components` reads them on macOS and Linux (no `..` anywhere,
//! no `.` first).

/// What [`super::host_path`] makes of a name and a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HostPath {
    /// Both are plain: the file is the path under the container's folder.
    Inside,
    /// Not a container name.
    BadName,
    /// The name is plain, the path could leave the container's folder.
    BadPath,
}

pub(super) fn host_path_check(name: &[u8], path: &[u8]) -> HostPath {
    if name.is_empty() || name[0] == b'.' {
        return HostPath::BadName;
    }
    let mut i = 0;
    while i < name.len() {
        if name[i] == b'/' {
            return HostPath::BadName;
        }
        i += 1;
    }
    let mut start = 0;
    while start < path.len() && path[start] == b'/' {
        start += 1;
    }
    if start < path.len() && path[start] == b'.' && (start + 1 == path.len() || path[start + 1] == b'/') {
        return HostPath::BadPath;
    }
    while start < path.len() {
        let mut end = start;
        while end < path.len() && path[end] != b'/' {
            end += 1;
        }
        if end - start == 2 && path[start] == b'.' && path[start + 1] == b'.' {
            return HostPath::BadPath;
        }
        if end == path.len() {
            break;
        }
        start = end + 1;
    }
    HostPath::Inside
}
