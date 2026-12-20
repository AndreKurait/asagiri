//! Whether a build step's mount target can go into the guest's mount lines.
//!
//! True when `target` is absolute (starts with `/`), holds no TAB and no LF
//! (they separate the fields and the lines of the guest's mount protocol),
//! and has no `/`-separated component equal to `..` (it would climb out of
//! the step's root). `/a..b` and `/a/.../b` are fine.

pub(super) fn mount_target_ok(target: &[u8]) -> bool {
    if target.is_empty() || target[0] != b'/' {
        return false;
    }
    let mut index = 0;
    while index < target.len() {
        let byte = target[index];
        if byte == b'\t' || byte == b'\n' {
            return false;
        }
        if byte == b'/'
            && target.len() - index >= 3
            && target[index + 1] == b'.'
            && target[index + 2] == b'.'
            && (target.len() - index == 3 || target[index + 3] == b'/')
        {
            // The component after this slash is "..".
            return false;
        }
        index += 1;
    }
    true
}
