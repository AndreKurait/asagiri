//! Whether `path` is a file on a WSL drive under `automount_root`: the root
//! starts and ends with `/`, the path holds no newline, carriage return or
//! NUL, and it is the root, one ASCII drive letter, `/` and a relative path
//! with at least one non-empty component and no `.` or `..` component.
//! `split_wsl_drive_path` then splits it after the drive letter. Proved for
//! every pair of strings by proofs/init-fsnotify-wsl-drive-path-ok.rs.

// The prover reads the byte ranges directly; `is_ascii_alphabetic` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn wsl_drive_path_ok(path: &str, automount_root: &str) -> bool {
    let root = automount_root.as_bytes();
    let bytes = path.as_bytes();
    if root.is_empty() || root[0] != b'/' || root[root.len() - 1] != b'/' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\n' || bytes[index] == b'\r' || bytes[index] == 0 {
            return false;
        }
        index += 1;
    }
    let n = root.len();
    if bytes.len() < n || bytes.len() - n < 3 {
        return false;
    }
    let mut at = 0;
    while at < n {
        if bytes[at] != root[at] {
            return false;
        }
        at += 1;
    }
    if !matches!(bytes[n], b'A'..=b'Z' | b'a'..=b'z') || bytes[n + 1] != b'/' {
        return false;
    }
    let mut has_component = false;
    let mut k = n + 2;
    while k < bytes.len() {
        // A `.` or `..` component starts here.
        if bytes[k] == b'.'
            && bytes[k - 1] == b'/'
            && (k + 1 == bytes.len() || bytes[k + 1] == b'/' || (bytes[k + 1] == b'.' && (k + 2 == bytes.len() || bytes[k + 2] == b'/')))
        {
            return false;
        }
        if bytes[k] != b'/' {
            has_component = true;
        }
        k += 1;
    }
    has_component
}
