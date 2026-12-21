//! How much of a process's cgroup path (`/proc/<pid>/cgroup`'s `0::` line)
//! names its systemd unit: up to the end of the deepest path component that
//! ends in `.service`, or the whole path when none does. The cut is always at
//! a `/` or at the end, so slicing the path there stays on a character
//! boundary.

pub(super) fn unit_end(path: &[u8]) -> usize {
    let mut end = path.len();
    while end >= 8 {
        if (end == path.len() || path[end] == b'/')
            && path[end - 8] == b'.'
            && path[end - 7] == b's'
            && path[end - 6] == b'e'
            && path[end - 5] == b'r'
            && path[end - 4] == b'v'
            && path[end - 3] == b'i'
            && path[end - 2] == b'c'
            && path[end - 1] == b'e'
        {
            return end;
        }
        end -= 1;
    }
    path.len()
}
