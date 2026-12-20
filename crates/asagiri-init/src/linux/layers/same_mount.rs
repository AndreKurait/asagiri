//! Whether two directories are on the same mount, from what `mount_of`
//! reads: the device number and, where the kernel tells it, the mount ID.

/// The same device, and the same mount ID when both have one: a missing ID
/// on either side is not taken as a different mount.
pub(super) fn same_mount(a: (u64, Option<u64>), b: (u64, Option<u64>)) -> bool {
    a.0 == b.0 && !matches!((a.1, b.1), (Some(x), Some(y)) if x != y)
}
