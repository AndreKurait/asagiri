//! Whether a version, already trimmed, names a non-release CI or RC test
//! build, read over its bytes: the part after the first `-` and before any
//! `+` starts with `dev` or `rc`, followed by nothing, a `.` or an ASCII digit
//! (`0.3.1-rc.42`, `v0.3.1-rc1`, `0.0.0-dev`; not `0.3.1-rcfeature` or
//! `0.3.1-alpha.1`). A leading `v` needs no skipping: it is not a `-`.

pub(super) fn test_build_bytes(version: &[u8]) -> bool {
    let mut dash = 0usize;
    while dash < version.len() && version[dash] != b'-' {
        dash += 1;
    }
    if dash == version.len() {
        return false;
    }
    let pre = dash + 1;
    let mut end = pre;
    while end < version.len() && version[end] != b'+' {
        end += 1;
    }
    let len = end - pre;
    let tag: usize = if len >= 3 && version[pre] == b'd' && version[pre + 1] == b'e' && version[pre + 2] == b'v' {
        3
    } else if len >= 2 && version[pre] == b'r' && version[pre + 1] == b'c' {
        2
    } else {
        return false;
    };
    tag == len || matches!(version[pre + tag], b'.' | b'0'..=b'9')
}
