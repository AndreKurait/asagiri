//! Whether the built-in terminal may open a link, read over the link's
//! bytes: `http://` or `https://`, then an address that starts with an
//! ASCII letter, digit or `[` (an IPv6 literal), at most 2048 bytes, all
//! visible ASCII (no space, control byte or non-ASCII byte, so it cannot read
//! as more than one address). Proved for every link by
//! proofs/asagiri-termwire-web-link.rs.

pub fn web_link(url: &str) -> bool {
    let bytes = url.as_bytes();
    let rest = if bytes.len() >= 8
        && bytes[0] == b'h'
        && bytes[1] == b't'
        && bytes[2] == b't'
        && bytes[3] == b'p'
        && bytes[4] == b's'
        && bytes[5] == b':'
        && bytes[6] == b'/'
        && bytes[7] == b'/'
    {
        8
    } else if bytes.len() >= 7
        && bytes[0] == b'h'
        && bytes[1] == b't'
        && bytes[2] == b't'
        && bytes[3] == b'p'
        && bytes[4] == b':'
        && bytes[5] == b'/'
        && bytes[6] == b'/'
    {
        7
    } else {
        return false;
    };
    if rest >= bytes.len() || !matches!(bytes[rest], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'[') || bytes.len() > 2048 {
        return false;
    }
    let mut index = 0usize;
    while index < bytes.len() {
        if !matches!(bytes[index], 0x21..=0x7e) {
            return false;
        }
        index += 1;
    }
    true
}
