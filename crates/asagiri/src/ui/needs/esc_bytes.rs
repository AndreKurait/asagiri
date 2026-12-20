//! An image name or a path inside a container made safe for a URL path or
//! query value of the engine's API: ASCII letters, digits and `/-._:@` stay
//! (the engine matches an image name without decoding `:` and `@`), every
//! other byte, `~` included, becomes `%XX` with two uppercase hex digits.

pub(super) fn esc_bytes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut index = 0usize;
    while index < s.len() {
        let b = s[index];
        if matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'/' | b'-' | b'.' | b'_' | b':' | b'@') {
            out.push(b);
        } else {
            let high = b >> 4;
            let low = b & 15;
            out.push(b'%');
            out.push(if high < 10 { b'0' + high } else { b'A' + high - 10 });
            out.push(if low < 10 { b'0' + low } else { b'A' + low - 10 });
        }
        index += 1;
    }
    out
}
