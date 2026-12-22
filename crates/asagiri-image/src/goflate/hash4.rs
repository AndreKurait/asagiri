//! The hash of four window bytes (Go's `hash4` in `deflate.go`): the bytes
//! read big-endian, multiplied by HASHMUL modulo 2^32, and the top HASH_BITS
//! bits kept, so every hash indexes the `hash_head` table of 2^HASH_BITS
//! entries. Proved by proofs/image-goflate-hash4.rs.

/// The bits of a hash, and of the `hash_head` table's size.
pub(super) const HASH_BITS: u32 = 17;
const HASHMUL: u32 = 0x1e35a7bd;

pub(super) fn hash4(b: &[u8]) -> u32 {
    (u32::from(b[3]) | u32::from(b[2]) << 8 | u32::from(b[1]) << 16 | u32::from(b[0]) << 24).wrapping_mul(HASHMUL) >> (32 - HASH_BITS)
}
