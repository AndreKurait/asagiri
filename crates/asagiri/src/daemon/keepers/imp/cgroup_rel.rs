//! A cgroup path read relative to the cgroup2 mount, as keepers.rs compares
//! them: `path` without a leading `/sys/fs/cgroup` (`str::strip_prefix`) and
//! then without its trailing `/` bytes (`str::trim_end_matches('/')`). Returns
//! the bounds `(start, end)` of that part of `path`.

/// `/sys/fs/cgroup`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CGROUP_MOUNT: [u8; 14] = [b'/', b's', b'y', b's', b'/', b'f', b's', b'/', b'c', b'g', b'r', b'o', b'u', b'p'];

pub(super) fn cgroup_rel(path: &[u8]) -> (usize, usize) {
    let mut index = 0usize;
    while index < CGROUP_MOUNT.len() && index < path.len() && path[index] == CGROUP_MOUNT[index] {
        index += 1;
    }
    let start = if index == CGROUP_MOUNT.len() { index } else { 0 };
    let mut end = path.len();
    while end > start && path[end - 1] == b'/' {
        end -= 1;
    }
    (start, end)
}
