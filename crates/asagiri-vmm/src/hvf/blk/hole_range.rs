//! The block-aligned part of a guest discard range that `F_PUNCHHOLE` frees.

/// APFS allocation block size; holes are punched in whole blocks.
pub(super) const APFS_BLOCK_SIZE: u64 = 4096;

/// `i64::MAX` rounded down to a block: the end of the last block an `off_t` can address.
const OFF_T_BLOCK_LIMIT: u64 = 0x7FFF_FFFF_FFFF_F000;

pub(super) fn hole_range(byte_off: u64, byte_len: u64) -> Option<(u64, u64)> {
    if byte_off > OFF_T_BLOCK_LIMIT {
        return None;
    }
    let start = (byte_off + APFS_BLOCK_SIZE - 1) & !(APFS_BLOCK_SIZE - 1);
    let end = std::cmp::min(byte_off.saturating_add(byte_len), OFF_T_BLOCK_LIMIT) & !(APFS_BLOCK_SIZE - 1);
    if end <= start {
        return None;
    }
    Some((start, end - start))
}
