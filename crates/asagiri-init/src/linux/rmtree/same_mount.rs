//! Whether two `(st_dev, statx mount id)` pairs name the same mount, the check
//! that keeps a recursive removal from crossing into another mount (a tmpfs or
//! a bind mount of the same filesystem) inside the tree.

pub(super) fn same_mount(a: (u64, Option<u64>), b: (u64, Option<u64>)) -> bool {
    a.0 == b.0 && !matches!((a.1, b.1), (Some(x), Some(y)) if x != y)
}
