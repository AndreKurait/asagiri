//! Whether a path is under WSL's automount root: `<automount_root><drive>/...`,
//! or `<automount_root><drive>` when `allow_drive_root` is true, with no
//! control characters and no `.` or `..` traversal components. The root
//! must start and end with `/`.

// Verus has no specification of u8::is_ascii_alphabetic; the byte ranges say the same.
#[allow(clippy::manual_is_ascii_check)]
pub fn is_wsl_drive_path(path_text: &str, automount_root: &str, allow_drive_root: bool) -> bool {
    let path = path_text.as_bytes();
    let root = automount_root.as_bytes();
    if root.is_empty() || root[0] != b'/' || root[root.len() - 1] != b'/' {
        return false;
    }
    let mut scan = 0usize;
    while scan < path.len() {
        if matches!(path[scan], b'\n' | b'\r' | 0) {
            return false;
        }
        scan += 1;
    }
    if path.len() < root.len() {
        return false;
    }
    let mut matched = 0usize;
    while matched < root.len() {
        if path[matched] != root[matched] {
            return false;
        }
        matched += 1;
    }
    let drive = root.len();
    if path.len() == drive || !matches!(path[drive], b'A'..=b'Z' | b'a'..=b'z') {
        return false;
    }
    if path.len() == drive + 1 {
        return allow_drive_root;
    }
    if path[drive + 1] != b'/' {
        return false;
    }
    // The parts after `<drive>/`: none may be `.` or `..`, and one must not
    // be empty unless the drive's root itself is allowed.
    let mut has_component = false;
    let mut start = drive + 2;
    let mut index = drive + 2;
    loop {
        if index == path.len() || path[index] == b'/' {
            let len = index - start;
            if (len == 1 && path[start] == b'.') || (len == 2 && path[start] == b'.' && path[start + 1] == b'.') {
                return false;
            }
            has_component = has_component || len > 0;
            if index == path.len() {
                return has_component || allow_drive_root;
            }
            start = index + 1;
        }
        index += 1;
    }
}
