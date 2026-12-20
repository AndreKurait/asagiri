//! Whether a packet is a standard DNS query with one well-formed question: the
//! only thing the agent sends, and so all that is passed to the Mac's
//! resolvers (some of which listen on the Mac's loopback). `question_end` is
//! the parent's parser of the question section.

pub(super) fn standard_query(q: &[u8], question_end: impl Fn(&[u8]) -> Option<usize>) -> bool {
    q.len() >= 12
        && q[2] & 0x80 == 0 // QR: a query
        && (q[2] >> 3) & 0x0f == 0 // OPCODE: QUERY
        && q[4] == 0 // one question
        && q[5] == 1
        && q[6] == 0 // no answers
        && q[7] == 0
        && question_end(q).is_some()
}
