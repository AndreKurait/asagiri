//! Whether a virtio-blk data segment would run past the end of the disk image.

/// Bytes per virtio-blk sector.
pub(super) const SECTOR_SIZE: u64 = 512;

pub(super) fn past_capacity(off: u64, len: u64, capacity_sectors: u64) -> bool {
    off.saturating_add(len) > capacity_sectors.saturating_mul(SECTOR_SIZE)
}
