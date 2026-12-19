//! How deep a mount target is, counting its path components.

/// How deep a mount target is: the number of its `/`-separated components
/// other than empty ones and `.`, so `.` is 0, `app` 1, `app/node_modules`
/// 2, and `app/./x` 2 like `app/x`. Each counted component is found at its
/// last byte: one that is not `/` and is followed by `/` or the end.
pub(super) fn mount_depth(target: &[u8]) -> usize {
    let mut count = 0;
    let mut i = 0;
    while i < target.len() {
        let last = i + 1 == target.len() || target[i + 1] == b'/';
        let dot = target[i] == b'.' && (i == 0 || target[i - 1] == b'/');
        if target[i] != b'/' && last && !dot {
            count += 1;
        }
        i += 1;
    }
    count
}
