//! The Windows path (`C:\Users\me\app`) of a WSL automount path
//! (`/mnt/c/Users/me/app`) under `automount_root` (`/mnt/`, starting and
//! ending in `/`): the single drive letter after the root, upper-cased, then
//! the path's non-empty components joined with `\`. None for a path outside
//! the root, a mount that is not one letter (`/mnt/mac/...`), a newline,
//! carriage return, NUL or tab anywhere, a `.` or `..` component, or a `\` or
//! `:` inside a component.

pub(super) fn wsl_windows_path(wsl_path: &[u8], automount_root: &[u8]) -> Option<Vec<u8>> {
    let root_len = automount_root.len();
    if root_len == 0 || automount_root[0] != b'/' || automount_root[root_len - 1] != b'/' {
        return None;
    }
    let len = wsl_path.len();
    let mut index = 0usize;
    while index < len {
        if matches!(wsl_path[index], b'\n' | b'\r' | 0 | b'\t') {
            return None;
        }
        index += 1;
    }
    if len <= root_len {
        return None;
    }
    index = 0;
    while index < root_len {
        if wsl_path[index] != automount_root[index] {
            return None;
        }
        index += 1;
    }
    let drive = match wsl_path[root_len] {
        c @ b'a'..=b'z' => c - 32,
        c @ b'A'..=b'Z' => c,
        _ => return None,
    };
    let mut out = Vec::new();
    out.push(drive);
    out.push(b':');
    out.push(b'\\');
    if len == root_len + 1 {
        return Some(out);
    }
    if wsl_path[root_len + 1] != b'/' {
        return None;
    }
    let mut start = root_len + 2;
    index = root_len + 2;
    while index < len {
        let c = wsl_path[index];
        if c == b'/' {
            let n = index - start;
            if (n == 1 && wsl_path[start] == b'.') || (n == 2 && wsl_path[start] == b'.' && wsl_path[start + 1] == b'.') {
                return None;
            }
            start = index + 1;
        } else {
            if c == b'\\' || c == b':' {
                return None;
            }
            if index == start && out.len() > 3 {
                out.push(b'\\');
            }
            out.push(c);
        }
        index += 1;
    }
    let n = len - start;
    if (n == 1 && wsl_path[start] == b'.') || (n == 2 && wsl_path[start] == b'.' && wsl_path[start + 1] == b'.') {
        return None;
    }
    Some(out)
}
