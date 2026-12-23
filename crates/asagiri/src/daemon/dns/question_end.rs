//! Where the first question of a DNS message ends: after the 12-byte header,
//! the name as labels of at most 63 bytes (so a compression pointer is
//! refused), then QTYPE and QCLASS. Returns the offset just past the first
//! question, if there is one.

pub(super) fn question_end(q: &[u8]) -> Option<usize> {
    if q.len() < 12 || (q[4] == 0 && q[5] == 0) {
        return None;
    }
    let mut i = 12;
    loop {
        let len = *q.get(i)? as usize;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None;
        }
        i += 1 + len;
    }
    if i + 5 <= q.len() { Some(i + 5) } else { None }
}
