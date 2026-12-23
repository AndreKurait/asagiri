//! The bytes a filesystem reports free: its available blocks times the
//! fragment size, held at `u64::MAX` when a filesystem reports more than
//! fits (a FUSE or network filesystem may report "unlimited" as all ones).

pub(super) fn bytes_free(blocks: u64, block_size: u64) -> u64 {
    blocks.saturating_mul(block_size)
}
