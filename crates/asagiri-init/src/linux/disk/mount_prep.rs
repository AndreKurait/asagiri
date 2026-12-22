//! What the data disk needs before it is mounted, from the device size, the
//! file system's block count and block size, and its error state. Proved for
//! every input by proofs/init-disk-mount-prep.rs.

/// The decision `prepare_before_mount_with_tools` acts on: nothing (the
/// zero-spawn fast path), an e2fsck repair, or e2fsck and then resize2fs to
/// this many blocks (with or without a recorded error state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MountPrep {
    Ready,
    Repair,
    Grow(u64),
    RepairAndGrow(u64),
}

pub(super) fn mount_prep(bytes: u64, blocks: u64, block_size: u64, has_errors: bool) -> MountPrep {
    let target_blocks = bytes / block_size;
    let needs_grow = target_blocks > blocks;
    match (has_errors, needs_grow) {
        (false, false) => MountPrep::Ready,
        (true, false) => MountPrep::Repair,
        (false, true) => MountPrep::Grow(target_blocks),
        (true, true) => MountPrep::RepairAndGrow(target_blocks),
    }
}
