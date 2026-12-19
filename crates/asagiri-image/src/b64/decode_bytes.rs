//! Base64 text to bytes as Docker reads it: ASCII whitespace and every `=`
//! are dropped wherever they are, both the standard (`+`, `/`) and the
//! URL-safe (`-`, `_`) alphabet are read, and unused trailing bits are
//! ignored.

pub(super) fn decode_bytes(text: &[u8]) -> Option<Vec<u8>> {
    let mut kept: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let c = text[index];
        if !matches!(c, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r' | b'=') {
            kept.push(c);
        }
        index += 1;
    }
    if kept.len() % 4 == 1 {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(kept.len() / 4 * 3 + 2);
    let mut start = 0;
    while start < kept.len() {
        let end = if kept.len() - start < 4 { kept.len() } else { start + 4 };
        let mut n = 0u32;
        let mut i = start;
        while i < end {
            let c = kept[i];
            let value = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' | b'-' => 62,
                b'/' | b'_' => 63,
                _ => return None,
            };
            n |= (value as u32) << (18 - 6 * (i - start));
            i += 1;
        }
        out.push((n >> 16) as u8);
        if end - start > 2 {
            out.push((n >> 8) as u8);
        }
        if end - start > 3 {
            out.push(n as u8);
        }
        start = end;
    }
    Some(out)
}
