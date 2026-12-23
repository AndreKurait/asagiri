//! Whether a picture may be fetched from `src`: a plain path on the
//! configured update feed's origin, or under a local test feed. The feed,
//! with white space (char::is_whitespace, by its UTF-8 bytes) taken off both
//! ends as str::trim does, must start `https://` and a host of ASCII
//! letters, digits, `-`, `.` and `:`, or `http://127.0.0.1:` or
//! `http://localhost:` and an all-digit port, either one ending at the
//! feed's first `/` after it or at its end. `src` must be that same text,
//! then `/`, then a nonempty path of ASCII letters, digits, `-`, `.`, `_`
//! and `/` that holds no `..`. With no feed nothing is allowed.

/// The start of an https feed.
#[allow(clippy::byte_char_slices)]
const HTTPS: [u8; 8] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/'];
/// The starts of a local test feed (`ASAGIRI_UPDATE_URL`).
#[allow(clippy::byte_char_slices)]
const LOOPBACK_IP: [u8; 17] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'1', b'2', b'7', b'.', b'0', b'.', b'0', b'.', b'1', b':'];
#[allow(clippy::byte_char_slices)]
const LOOPBACK_NAME: [u8; 17] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b':'];

// The prover reads byte ranges, not the u8::is_ascii_* methods.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn src_ok(src: &str, feed: Option<&str>) -> bool {
    let f = match feed {
        Some(feed) => feed.as_bytes(),
        None => return false,
    };
    let s = src.as_bytes();
    // The feed's white space: U+0009 to U+000D, U+0020; U+0085, U+00A0;
    // U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000.
    // First off its start, a whole character at a time.
    let mut start = 0;
    let mut white = true;
    while white {
        let rest = f.len() - start;
        let one = rest >= 1 && matches!(f[start], b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
        let two = rest >= 2 && f[start] == 0xc2 && matches!(f[start + 1], 0x85 | 0xa0);
        let three = rest >= 3
            && ((f[start] == 0xe1 && f[start + 1] == 0x9a && f[start + 2] == 0x80)
                || (f[start] == 0xe2 && f[start + 1] == 0x80 && matches!(f[start + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (f[start] == 0xe2 && f[start + 1] == 0x81 && f[start + 2] == 0x9f)
                || (f[start] == 0xe3 && f[start + 1] == 0x80 && f[start + 2] == 0x80));
        if one {
            start += 1;
        } else if two {
            start += 2;
        } else if three {
            start += 3;
        } else {
            white = false;
        }
    }
    // Then off its end: the last character is white space when its last
    // one, two or three bytes are one of those.
    let mut end = f.len();
    white = true;
    while white {
        let rest = end - start;
        let one = rest >= 1 && matches!(f[end - 1], b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
        let two = rest >= 2 && f[end - 2] == 0xc2 && matches!(f[end - 1], 0x85 | 0xa0);
        let three = rest >= 3
            && ((f[end - 3] == 0xe1 && f[end - 2] == 0x9a && f[end - 1] == 0x80)
                || (f[end - 3] == 0xe2 && f[end - 2] == 0x80 && matches!(f[end - 1], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (f[end - 3] == 0xe2 && f[end - 2] == 0x81 && f[end - 1] == 0x9f)
                || (f[end - 3] == 0xe3 && f[end - 2] == 0x80 && f[end - 1] == 0x80));
        if one {
            end -= 1;
        } else if two {
            end -= 2;
        } else if three {
            end -= 3;
        } else {
            white = false;
        }
    }
    let t = &f[start..end];
    let https = t.starts_with(&HTTPS);
    let p = if https {
        8
    } else if t.starts_with(&LOOPBACK_IP) || t.starts_with(&LOOPBACK_NAME) {
        17
    } else {
        return false;
    };
    // The host (https) or the port (a test feed), to the first `/`.
    let mut h = p;
    while h < t.len() && t[h] != b'/' {
        let b = t[h];
        let ok = if https {
            matches!(b, b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'.' | b':')
        } else {
            matches!(b, b'0'..=b'9')
        };
        if !ok {
            return false;
        }
        h += 1;
    }
    if h == p {
        return false;
    }
    // `src`: that origin, `/`, then the path.
    if s.len() <= h || s.len() - h < 2 || !s.starts_with(&t[..h]) || s[h] != b'/' {
        return false;
    }
    let mut i = h + 1;
    while i < s.len() {
        let b = s[i];
        if !matches!(b, b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'.' | b'_' | b'/') {
            return false;
        }
        if b == b'.' && i + 1 < s.len() && s[i + 1] == b'.' {
            return false;
        }
        i += 1;
    }
    true
}
