//! The first line of a `/proc/<pid>/cgroup` snapshot that starts with `0::`
//! (the unified cgroup v2 hierarchy): the offsets of the rest of that line,
//! after the prefix and before its `\n` or the end. Later `0::` lines and v1
//! lines (`12:memory:/...`) are ignored.

pub(super) fn unified_cgroup_line(cgroup: &[u8]) -> Option<(usize, usize)> {
    let mut line = 0;
    while line < cgroup.len() {
        let mut end = line;
        while end < cgroup.len() && cgroup[end] != b'\n' {
            end += 1;
        }
        if end - line >= 3 && cgroup[line] == b'0' && cgroup[line + 1] == b':' && cgroup[line + 2] == b':' {
            return Some((line + 3, end));
        }
        line = end + 1;
    }
    None
}
