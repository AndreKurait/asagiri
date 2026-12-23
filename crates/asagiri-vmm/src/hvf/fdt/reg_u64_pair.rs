//! A 64-bit address and size as the four big-endian cells of a `reg` entry
//! (`#address-cells = 2`, `#size-cells = 2`): high word first.

pub(super) fn reg_u64_pair(addr: u64, size: u64) -> [u32; 4] {
    [(addr >> 32) as u32, addr as u32, (size >> 32) as u32, size as u32]
}
