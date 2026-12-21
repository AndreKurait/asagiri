//! FNV-1a over 64 bits: start from the offset basis and, for each byte, xor
//! it in and multiply by the FNV prime modulo 2^64. [`super::file_hash`]
//! writes the result in hex.

pub(super) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    h
}
