//! The cgroup v2 path, relative to the unified hierarchy's root, in the bytes
//! of `/proc/self/cgroup`, read as `str::lines`, `find_map` with
//! `strip_prefix("0::")`, `str::trim` (`trim`) and `trim_start_matches('/')`
//! read it: the first `0::` line's path without white space around it and
//! without its leading `/`s; empty (the root) when no line is for cgroup v2.

pub(super) fn cgroup2_path(s: &[u8], trim: impl Fn(&[u8]) -> &[u8]) -> &[u8] {
    let mut line = 0usize;
    while line < s.len() {
        let mut end = line;
        while end < s.len() && s[end] != b'\n' {
            end += 1;
        }
        // A line's `\r` before its `\n`, which `str::lines` drops, is white
        // space that `trim` drops too.
        let text = &s[line..end];
        if text.len() >= 3 && text[0] == b'0' && text[1] == b':' && text[2] == b':' {
            let mut path = trim(&text[3..]);
            // Every leading `/`, as `trim_start_matches('/')` removes them.
            while !path.is_empty() && path[0] == b'/' {
                path = &path[1..];
            }
            return path;
        }
        // Past the line's `\n`, or at the end of the text.
        line = if end < s.len() { end + 1 } else { end };
    }
    &[]
}
