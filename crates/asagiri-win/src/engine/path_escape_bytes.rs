//! A value made safe for a path segment or query parameter of the engine's
//! API (image, container and volume names, search terms): ASCII letters,
//! digits and `-._~:/@` stay, every other byte becomes `%XX` with two
//! uppercase hex digits.

pub(super) fn path_escape_bytes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut index = 0usize;
    while index < s.len() {
        let b = s[index];
        if matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'.' | b'_' | b'~' | b':' | b'/' | b'@') {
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
