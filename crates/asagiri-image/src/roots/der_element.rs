//! One DER element at the start of `b`: its tag, its content and what
//! follows it. The length is either one byte below 0x80 or 0x81 to 0x84
//! followed by that many big-endian length bytes; None when the input ends
//! before the length or the content does.

pub(super) fn der_element(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    if b.len() < 2 {
        return None;
    }
    let tag = b[0];
    let first = b[1];
    let rest = &b[2..];
    let (len, rest) = if first < 0x80 {
        (first as usize, rest)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let mut len = 0usize;
        let mut index = 0usize;
        while index < n {
            len = len * 256 + rest[index] as usize;
            index += 1;
        }
        (len, &rest[n..])
    };
    if rest.len() < len {
        return None;
    }
    Some((tag, &rest[..len], &rest[len..]))
}
