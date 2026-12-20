//! Whether a picture's address is a plain path under the feed's origin,
//! over their bytes: the address starts with the feed's first `origin`
//! bytes (origin_len.rs; 0 means no origin) and a `/`, and the rest is not
//! empty, holds no `..`, and only ASCII letters, digits and `- . _ /`, so no
//! query, userinfo, escape or backslash gets through.

pub(super) fn under_origin(src: &[u8], feed: &[u8], origin: usize) -> bool {
    if origin == 0 || origin > feed.len() || origin >= src.len() || src.len() - origin < 2 {
        return false;
    }
    let mut i = 0usize;
    while i < origin {
        if src[i] != feed[i] {
            return false;
        }
        i += 1;
    }
    if src[origin] != b'/' {
        return false;
    }
    let mut j = origin + 1;
    while j < src.len() {
        let b = src[j];
        if !matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'.' | b'_' | b'/') {
            return false;
        }
        if b == b'.' && j + 1 < src.len() && src[j + 1] == b'.' {
            return false;
        }
        j += 1;
    }
    true
}
