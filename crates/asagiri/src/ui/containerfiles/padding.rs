//! The zero bytes after a tar header or record of `size` bytes, up to the
//! next 512-byte block.

pub(super) fn padding(size: u64) -> usize {
    ((512 - size % 512) % 512) as usize
}
