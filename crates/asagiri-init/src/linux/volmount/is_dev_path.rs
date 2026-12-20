//! Whether a mount device names something under `/dev`: `/dev` itself, a
//! path below it, or any absolute path that lexically normalises there.

/// True for `/dev` and `/dev/...`, and for an absolute path whose first
/// component is `dev` after dropping empty and `.` components and letting
/// each `..` drop the component before it (`/tmp/../dev/vda`, `//dev`). The
/// depth and whether the bottom component is `dev` are all of the stack that
/// matters. Symlinks are not resolved.
pub(super) fn is_dev_path(device: &[u8]) -> bool {
    if device.is_empty() || device[0] != b'/' {
        return false;
    }
    if device.len() >= 4 && device[1] == b'd' && device[2] == b'e' && device[3] == b'v' && (device.len() == 4 || device[4] == b'/') {
        return true;
    }
    let mut depth = 0usize;
    let mut first_is_dev = false;
    let mut start = 1;
    let mut at = 1;
    loop {
        if at == device.len() || device[at] == b'/' {
            let len = at - start;
            if len == 2 && device[start] == b'.' && device[start + 1] == b'.' {
                depth = depth.saturating_sub(1);
            } else if len > 1 || (len == 1 && device[start] != b'.') {
                if depth == 0 {
                    first_is_dev = len == 3 && device[start] == b'd' && device[start + 1] == b'e' && device[start + 2] == b'v';
                }
                depth += 1;
            }
            if at == device.len() {
                return depth > 0 && first_is_dev;
            }
            start = at + 1;
        }
        at += 1;
    }
}
