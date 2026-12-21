//! A query value with every byte outside the unreserved set (A-Z, a-z, 0-9,
//! `-`, `_`, `.` and `~`) written as % and two uppercase hex digits, so the
//! value cannot end early or add a parameter. proofs/asagiri-share-percent-encode.rs verifies
//! this exact function with Verus.

pub(super) fn percent_encode(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let b = s[i];
        if matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~') {
            out.push(b);
        } else {
            let (hi, lo) = (b >> 4, b & 0x0f);
            out.push(b'%');
            out.push(if hi < 10 { b'0' + hi } else { b'A' + hi - 10 });
            out.push(if lo < 10 { b'0' + lo } else { b'A' + lo - 10 });
        }
        i += 1;
    }
    out
}
