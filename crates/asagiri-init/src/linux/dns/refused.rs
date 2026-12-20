//! REFUSED for query `q`, whose question ends at `end`: the query's first
//! `end` bytes with QR and RA set, RD kept, opcode, AA, TC and Z cleared,
//! RCODE 5 (REFUSED), and the answer, authority and additional counts zero.

pub(super) fn refused(q: &[u8], end: usize) -> Vec<u8> {
    let mut r = Vec::with_capacity(end);
    r.extend_from_slice(&q[..end]);
    r[2] = 0x80 | (q[2] & 0x01); // QR, RD kept
    r[3] = 0x80 | 5; // RA, REFUSED
    let mut k = 6;
    while k < 12 {
        r[k] = 0;
        k += 1;
    }
    r
}
