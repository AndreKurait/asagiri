//! Where the initrd goes in guest memory: `initrd_start` gives the first
//! 2 MiB boundary at least 2 MiB past the end of the kernel image, or `None`
//! when that address does not fit in a `u64` (a corrupt `image_size` in the
//! kernel Image header), so the initrd is never written over the kernel.

/// Alignment of the initrd, and the least gap between kernel and initrd.
const INITRD_ALIGN: u64 = 2 << 20;

pub(super) fn initrd_start(kernel_gpa: u64, image_size: u64) -> Option<u64> {
    let floor = kernel_gpa.checked_add(image_size)?.checked_add(INITRD_ALIGN)?;
    Some(floor.checked_add(INITRD_ALIGN - 1)? & !(INITRD_ALIGN - 1))
}
