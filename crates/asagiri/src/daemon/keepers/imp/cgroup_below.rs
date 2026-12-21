//! Whether one cgroup path equals another or lies beneath it (keepers.rs
//! `cgroup_equal_or_below`): both are read through `rel` (the parent's
//! `cgroup_rel`); an empty expected path matches nothing, and `<e>extra` is
//! not beneath `<e>`.

pub(super) fn cgroup_below(actual: &[u8], expected: &[u8], rel: impl Fn(&[u8]) -> (usize, usize)) -> bool {
    let (a_start, a_end) = rel(actual);
    let (e_start, e_end) = rel(expected);
    let a_len = a_end - a_start;
    let e_len = e_end - e_start;
    if e_len == 0 || a_len < e_len {
        return false;
    }
    let mut index = 0usize;
    while index < e_len {
        if actual[a_start + index] != expected[e_start + index] {
            return false;
        }
        index += 1;
    }
    a_len == e_len || actual[a_start + e_len] == b'/'
}
