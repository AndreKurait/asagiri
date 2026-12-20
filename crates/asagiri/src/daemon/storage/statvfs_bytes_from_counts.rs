//! Bytes in use and capacity of a filesystem from its `statvfs` block
//! counts: `f_frsize` is the unit (`f_bsize` when it is 0), used blocks are
//! `f_blocks - f_bfree` (not `f_bavail`, which also subtracts root's
//! reserve), and both products saturate.

pub(super) fn statvfs_bytes_from_counts(blocks: u64, bfree: u64, frsize: u64, bsize: u64) -> (u64, u64) {
    let unit = if frsize > 0 { frsize } else { bsize };
    (blocks.saturating_sub(bfree).saturating_mul(unit), blocks.saturating_mul(unit))
}
