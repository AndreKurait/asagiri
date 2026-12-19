//! The bytes of `one_line`: scanning from the left, each `\r\n` pair becomes
//! one space, each other `\n` or `\r` one space, and every other byte stays.
//! (What `s.replace("\r\n", " ").replace(['\n', '\r'], " ")` gives.) Only
//! ASCII bytes are replaced, by an ASCII byte, so UTF-8 text stays UTF-8.

pub(super) fn one_line_bytes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0usize;
    while i < s.len() {
        if s[i] == b'\r' && i + 1 < s.len() && s[i + 1] == b'\n' {
            out.push(b' ');
            i += 2;
        } else if s[i] == b'\n' || s[i] == b'\r' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}
