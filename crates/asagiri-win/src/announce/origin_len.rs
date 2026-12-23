//! How long the origin of the configured update feed (already trimmed) is,
//! over its bytes, or 0 when pictures may come from nowhere: `https://` and
//! a non-empty host of ASCII letters, digits and `- . :`, or a local test
//! feed, `http://127.0.0.1:` or `http://localhost:` and a non-empty port of
//! digits; either up to the first `/` or the end. The origin is the bytes
//! before the returned length; a picture's address must continue it with `/`.

/// `https://`, byte by byte.
#[allow(clippy::byte_char_slices)]
const HTTPS: [u8; 8] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/'];

/// `http://127.0.0.1:`, byte by byte.
#[allow(clippy::byte_char_slices)]
const LOOPBACK: [u8; 17] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'1', b'2', b'7', b'.', b'0', b'.', b'0', b'.', b'1', b':'];

/// `http://localhost:`, byte by byte.
#[allow(clippy::byte_char_slices)]
const LOCALHOST: [u8; 17] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b':'];

// The prover reads the digit range directly; `is_ascii_digit` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn origin_len(feed: &[u8]) -> usize {
    let mut https = feed.len() >= HTTPS.len();
    let mut i = 0usize;
    while https && i < HTTPS.len() {
        https = feed[i] == HTTPS[i];
        i += 1;
    }
    let mut ip = feed.len() >= LOOPBACK.len();
    let mut name = feed.len() >= LOCALHOST.len();
    let mut j = 0usize;
    while (ip || name) && j < LOOPBACK.len() {
        ip = ip && feed[j] == LOOPBACK[j];
        name = name && feed[j] == LOCALHOST[j];
        j += 1;
    }
    let start = if https { HTTPS.len() } else if ip || name { LOOPBACK.len() } else { 0 };
    if start == 0 {
        return 0;
    }
    let mut end = start;
    while end < feed.len() && feed[end] != b'/' {
        let b = feed[end];
        let ok = if https {
            matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'.' | b':')
        } else {
            matches!(b, b'0'..=b'9')
        };
        if !ok {
            return 0;
        }
        end += 1;
    }
    if end == start { 0 } else { end }
}
