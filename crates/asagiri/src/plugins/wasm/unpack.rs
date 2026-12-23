//! Splits the guest ABI's packed `(ptr << 32) | len` answer into its two
//! unsigned 32-bit halves.

pub(super) fn unpack(packed: i64) -> (usize, usize) {
    let u = packed as u64;
    ((u >> 32) as usize, (u & 0xFFFF_FFFF) as usize)
}
