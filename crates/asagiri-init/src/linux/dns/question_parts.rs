//! The first question of a query, read without trusting the caller to have
//! checked the length: exactly one question (QDCOUNT 1), then after the
//! 12-byte header a name of labels of at most 63 bytes (so a compression
//! pointer is refused) up to the root label, then QTYPE and QCLASS inside
//! the message. Returns the name's labels joined by dots as sent (not yet
//! lowercased), QTYPE, and the offset just past QCLASS.

pub(super) fn question_parts(q: &[u8]) -> Option<(Vec<u8>, u16, usize)> {
    if q.len() < 6 || q[4] != 0 || q[5] != 1 {
        return None;
    }
    let mut i = 12;
    let mut name = Vec::new();
    loop {
        let len = *q.get(i)? as usize;
        if len == 0 {
            i += 1;
            break;
        }
        if len > 63 {
            return None; // compression in a question: not from a sane client
        }
        if i + 1 + len > q.len() {
            return None;
        }
        if !name.is_empty() {
            name.push(b'.');
        }
        let mut k = i + 1;
        while k < i + 1 + len {
            name.push(q[k]);
            k += 1;
        }
        i += 1 + len;
    }
    // QCLASS must be there too: both callers copy q[12..end], and a slice
    // past the packet would abort PID 1 (panic = "abort"), and with it the VM.
    if i + 4 > q.len() {
        return None;
    }
    Some((name, q[i] as u16 * 256 + q[i + 1] as u16, i + 4))
}
