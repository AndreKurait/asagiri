//! NXDOMAIN for a query a DoH/DoT `Supplemental` resolver confirmed has no
//! `A` or `AAAA` records: the query's header and question with QR and RA
//! set, opcode and RD kept, QDCOUNT 1 with a question (0 without), every
//! other count 0, and RCODE 3. `question_end` is the parent's parser of the
//! question section.

pub(super) fn nxdomain_reply(query: &[u8], question_end: impl Fn(&[u8]) -> Option<usize>) -> Vec<u8> {
    let end = question_end(query).unwrap_or(12).min(query.len());
    let mut r = Vec::new();
    r.extend_from_slice(&query[..end]);
    r[2] = 0x80 | (query[2] & 0x79); // QR, opcode and RD kept
    r[3] = 0x80 | 3; // RA, NXDOMAIN
    r[6] = 0;
    r[7] = 0;
    r[8] = 0;
    r[9] = 0;
    r[10] = 0;
    r[11] = 0;
    if end > 12 {
        r[4] = 0;
        r[5] = 1;
    } else {
        r[4] = 0;
        r[5] = 0;
    }
    r
}
