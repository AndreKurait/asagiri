//! An XDR variable-length opaque appended to a reply (RFC 4506 section
//! 4.10): its length as a big-endian u32, the bytes, then zero bytes up to
//! the next multiple of four of the whole reply. `u32::to_be_bytes` and
//! `resize(len.div_ceil(4) * 4, 0)` of the old code written as pushes, so
//! the proof sees them. Proved for every input by
//! proofs/asagiri-nfs-put-opaque.rs.

pub(super) fn put_opaque(out: &mut Vec<u8>, v: &[u8]) {
    let n = v.len() as u32;
    out.push((n >> 24) as u8);
    out.push((n >> 16) as u8);
    out.push((n >> 8) as u8);
    out.push(n as u8);
    out.extend_from_slice(v);
    let pad = (4 - out.len() % 4) % 4;
    let mut padded = 0;
    while padded < pad {
        out.push(0);
        padded += 1;
    }
}
