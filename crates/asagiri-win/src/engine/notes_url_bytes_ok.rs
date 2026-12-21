//! What's new's Read more, read over the address's bytes: the feed names the
//! page, so only one of Asagiri's releases on GitHub is opened. The address
//! starts with RELEASES; the rest is ASCII letters, digits and `- . _ ~ / #`,
//! with no `..`.

/// `https://github.com/AndreKurait/asagiri/releases/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const RELEASES: [u8; 48] = [
    b'h', b't', b't', b'p', b's', b':', b'/', b'/',
    b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/',
    b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/',
    b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/',
    b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/',
];

pub(super) fn notes_url_bytes_ok(url: &[u8]) -> bool {
    if url.len() < RELEASES.len() {
        return false;
    }
    let mut index = 0usize;
    while index < RELEASES.len() {
        if url[index] != RELEASES[index] {
            return false;
        }
        index += 1;
    }
    while index < url.len() {
        let b = url[index];
        if !matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b'#') {
            return false;
        }
        if b == b'.' && url[index - 1] == b'.' {
            return false;
        }
        index += 1;
    }
    true
}
