//! A string's bytes in JSON string form, without the quotes: `"`, `\`, LF,
//! CR and TAB become their two-byte escapes, every other byte below 0x20
//! becomes `\u00xx` with lowercase hex digits, and every other byte (UTF-8
//! sequences included) is copied. Proved for every byte string by
//! proofs/xtask-main-json-escape.rs.

pub(super) fn json_escape_bytes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut index = 0usize;
    while index < s.len() {
        let b = s[index];
        if b == b'"' {
            out.push(b'\\');
            out.push(b'"');
        } else if b == b'\\' {
            out.push(b'\\');
            out.push(b'\\');
        } else if b == b'\n' {
            out.push(b'\\');
            out.push(b'n');
        } else if b == b'\r' {
            out.push(b'\\');
            out.push(b'r');
        } else if b == b'\t' {
            out.push(b'\\');
            out.push(b't');
        } else if b < 0x20 {
            let low = b & 15;
            out.push(b'\\');
            out.push(b'u');
            out.push(b'0');
            out.push(b'0');
            out.push(b'0' + (b >> 4));
            out.push(if low < 10 { b'0' + low } else { b'a' + low - 10 });
        } else {
            out.push(b);
        }
        index += 1;
    }
    out
}
