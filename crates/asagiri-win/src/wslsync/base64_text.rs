//! Standard base64 (RFC 4648: `A`-`Z`, `a`-`z`, `0`-`9`, `+`, `/`, `=`
//! padding), the text `base64 -d` in WSL reads back: each group of up to
//! three bytes, read as one 24-bit number high byte first (missing bytes
//! zero), becomes four digits of its 6-bit parts, high part first, and the
//! digits past the group's bytes are `=`.

pub(super) fn base64(bytes: &[u8]) -> String {
    let len = bytes.len();
    let mut out = String::new();
    let mut i = 0usize;
    while i < len {
        let c = std::cmp::min(len - i, 3);
        let b0 = bytes[i] as u32;
        let b1 = if c > 1 { bytes[i + 1] as u32 } else { 0 };
        let b2 = if c > 2 { bytes[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        let parts = [(n >> 18) & 63, (n >> 12) & 63, (n >> 6) & 63, n & 63];
        let mut j = 0usize;
        while j < 4 {
            let v = parts[j] as u8;
            let digit = if j > c {
                b'='
            } else if v < 26 {
                b'A' + v
            } else if v < 52 {
                b'a' + (v - 26)
            } else if v < 62 {
                b'0' + (v - 52)
            } else if v == 62 {
                b'+'
            } else {
                b'/'
            };
            out.push(digit as char);
            j += 1;
        }
        i += c;
    }
    out
}
