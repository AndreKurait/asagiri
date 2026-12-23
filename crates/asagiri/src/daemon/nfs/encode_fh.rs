//! A file handle: the generation, then the handle's index, each as eight
//! big-endian bytes (`to_be_bytes` of the old code written out, so the
//! proof sees it). Proved for every pair by proofs/asagiri-nfs-encode-fh.rs.

pub(super) fn encode_fh(generation: u64, i: u64) -> [u8; 16] {
    [
        (generation >> 56) as u8,
        (generation >> 48) as u8,
        (generation >> 40) as u8,
        (generation >> 32) as u8,
        (generation >> 24) as u8,
        (generation >> 16) as u8,
        (generation >> 8) as u8,
        generation as u8,
        (i >> 56) as u8,
        (i >> 48) as u8,
        (i >> 40) as u8,
        (i >> 32) as u8,
        (i >> 24) as u8,
        (i >> 16) as u8,
        (i >> 8) as u8,
        i as u8,
    ]
}
