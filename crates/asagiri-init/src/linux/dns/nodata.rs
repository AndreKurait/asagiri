//! A NOERROR reply with zero answers (NODATA) for a query with this `id`,
//! RD flag and `question` section: the 12-byte header (ID big-endian; QR,
//! RD as asked, RA, RCODE 0; one question, no records), then the question
//! as asked.

pub(super) fn nodata(id: u16, rd: bool, question: &[u8]) -> Vec<u8> {
    let mut r = Vec::with_capacity(12 + question.len());
    r.extend_from_slice(&[(id >> 8) as u8, id as u8]);
    r.extend_from_slice(&[0x80 | rd as u8, 0x80]); // response, RD as asked, recursion available, NOERROR
    r.extend_from_slice(&[0, 1]);
    r.extend_from_slice(&[0; 6]);
    r.extend_from_slice(question);
    r
}
