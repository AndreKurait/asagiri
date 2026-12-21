//! What growing the mounted data disk's ext4 to its device needs, from the
//! device size, the file system's block count and its block size. Proved
//! for every input by proofs/init-disk-grow-plan.rs.

/// The decision `grow_device` acts on: refuse a block count that is 0 or
/// beyond the device (or a zero block size); nothing to do when the file
/// system fills the device; grow offline (sparse_super2, which the kernel
/// cannot grow mounted); or grow online to this many blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GrowPlan {
    InvalidBlockCount,
    Unchanged,
    NeedsOffline,
    Resize(u64),
}

pub(super) fn grow_plan(bytes: u64, current: u64, block_size: u64, sparse_super2: bool) -> GrowPlan {
    if block_size == 0 {
        return GrowPlan::InvalidBlockCount;
    }
    let blocks = bytes / block_size;
    if current == 0 || current > blocks {
        return GrowPlan::InvalidBlockCount;
    }
    if blocks == current {
        return GrowPlan::Unchanged;
    }
    if sparse_super2 {
        return GrowPlan::NeedsOffline;
    }
    GrowPlan::Resize(blocks)
}
