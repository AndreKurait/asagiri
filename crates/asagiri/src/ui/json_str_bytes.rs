//! A JSON string literal over UTF-8 bytes, for the events the page
//! evaluates as script (`asagiri.on({...})`): a quote, the text with `"`,
//! `\` and newline escaped by a backslash and every other byte below 0x20
//! written as `\u00` and two lowercase hex digits, then a quote. Every other
//! byte, those of multi-byte characters included, is copied. Proved for
//! every input by proofs/asagiri-ui-json-str.rs: the literal decodes back to
//! exactly the text, so it ends at its closing quote and holds no raw
//! control byte.

pub(super) fn json_str_bytes(v: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'"');
    let mut index = 0usize;
    while index < v.len() {
        let byte = v[index];
        if byte == b'"' || byte == b'\\' {
            out.push(b'\\');
            out.push(byte);
        } else if byte == b'\n' {
            out.push(b'\\');
            out.push(b'n');
        } else if byte < 0x20 {
            let low = if byte < 16 { byte } else { byte - 16 };
            out.push(b'\\');
            out.push(b'u');
            out.push(b'0');
            out.push(b'0');
            out.push(if byte < 16 { b'0' } else { b'1' });
            out.push(if low < 10 { b'0' + low } else { b'a' + low - 10 });
        } else {
            out.push(byte);
        }
        index += 1;
    }
    out.push(b'"');
    out
}
