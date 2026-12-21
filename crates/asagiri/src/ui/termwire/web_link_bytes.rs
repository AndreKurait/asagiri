//! Whether the built-in terminal may open a link, read over the link's
//! bytes: `http://` or `https://`, then an address that starts with an
//! ASCII letter, digit or `[` (an IPv6 literal), at most 2048 bytes, all
//! visible ASCII (no space, control byte or non-ASCII byte, so it cannot read
//! as more than one address).

pub(super) fn web_link_bytes(url: &[u8]) -> bool {
    let rest = if url.len() >= 8
        && url[0] == b'h'
        && url[1] == b't'
        && url[2] == b't'
        && url[3] == b'p'
        && url[4] == b's'
        && url[5] == b':'
        && url[6] == b'/'
        && url[7] == b'/'
    {
        8
    } else if url.len() >= 7
        && url[0] == b'h'
        && url[1] == b't'
        && url[2] == b't'
        && url[3] == b'p'
        && url[4] == b':'
        && url[5] == b'/'
        && url[6] == b'/'
    {
        7
    } else {
        return false;
    };
    if rest >= url.len() || !matches!(url[rest], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'[') || url.len() > 2048 {
        return false;
    }
    let mut index = 0usize;
    while index < url.len() {
        if !matches!(url[index], 0x21..=0x7e) {
            return false;
        }
        index += 1;
    }
    true
}
