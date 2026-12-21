//! What's new's Read more: the feed names the page, so only one of
//! Asagiri's releases on GitHub is opened. Read over the address's bytes:
//! `https://github.com/AndreKurait/asagiri/releases/`, then only ASCII
//! letters, digits and `-._~/#`, never two dots in a row. Proved for every
//! address by proofs/asagiri-ui-notes-url-ok.rs.

pub(super) fn notes_url_ok(url: &str) -> bool {
    let bytes = url.as_bytes();
    let prefix = "https://github.com/AndreKurait/asagiri/releases/".as_bytes();
    if bytes.len() < prefix.len() {
        return false;
    }
    let mut index = 0usize;
    while index < prefix.len() {
        if bytes[index] != prefix[index] {
            return false;
        }
        index += 1;
    }
    while index < bytes.len() {
        let byte = bytes[index];
        if !matches!(byte, b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'.' | b'_' | b'~' | b'/' | b'#') {
            return false;
        }
        if byte == b'.' && index > prefix.len() && bytes[index - 1] == b'.' {
            return false;
        }
        index += 1;
    }
    true
}
