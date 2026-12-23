//! Zero bytes that fill a tar body up to the next block.

/// The tar block size.
pub const BLOCK: usize = 512;

/// Bytes of zeros after a body of `size` bytes, up to the next block.
pub fn padding(size: u64) -> usize {
    ((BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64) as usize
}
