//! The generation and index a file handle holds: exactly 16 bytes, two
//! big-endian `u64`s (`try_into` and `from_be_bytes` of the old code
//! written out, so the proof sees them). Proved for every slice by
//! proofs/asagiri-nfs-decode-fh.rs.

pub(super) fn decode_fh(fh: &[u8]) -> Option<(u64, u64)> {
    if fh.len() != 16 {
        return None;
    }
    let generation = ((fh[0] as u64) << 56)
        | ((fh[1] as u64) << 48)
        | ((fh[2] as u64) << 40)
        | ((fh[3] as u64) << 32)
        | ((fh[4] as u64) << 24)
        | ((fh[5] as u64) << 16)
        | ((fh[6] as u64) << 8)
        | (fh[7] as u64);
    let i = ((fh[8] as u64) << 56)
        | ((fh[9] as u64) << 48)
        | ((fh[10] as u64) << 40)
        | ((fh[11] as u64) << 32)
        | ((fh[12] as u64) << 24)
        | ((fh[13] as u64) << 16)
        | ((fh[14] as u64) << 8)
        | (fh[15] as u64);
    Some((generation, i))
}
