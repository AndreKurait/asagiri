//! Where the fields of `GET /path HTTP/1.1` end, at the start of a stream.
//!
//! Some((end, method_end, path_end)) when a CR or LF occurs in the first
//! LINE_LIMIT bytes and the text before the first one is exactly three fields
//! split by single spaces: a method of 1 to 16 letters A-Z, a path (it may be
//! empty) and a version starting with `HTTP/`. `end` is that CR or LF and the
//! other two are the spaces. parse_request_line also needs the line to be UTF-8.
//! proofs/asagiri-share-request-line-fields.rs verifies this exact function body with Verus.

/// Only this many bytes are searched for the end of the line.
const LINE_LIMIT: usize = 8192;

/// What the version field starts with.
#[allow(clippy::byte_char_slices)]
const HTTP_SLASH: [u8; 5] = [b'H', b'T', b'T', b'P', b'/'];

// The prover does not know u8::is_ascii_uppercase; the range pattern is the same test.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn request_line_fields(b: &[u8]) -> Option<(usize, usize, usize)> {
    let limit = std::cmp::min(b.len(), LINE_LIMIT);
    let mut method_end: Option<usize> = None;
    let mut path_end: Option<usize> = None;
    let mut end = 0;
    while end < limit {
        let c = b[end];
        if c == b'\r' || c == b'\n' {
            break;
        }
        if c == b' ' {
            if method_end.is_none() {
                method_end = Some(end);
            } else if path_end.is_none() {
                path_end = Some(end);
            } else {
                return None;
            }
        }
        end += 1;
    }
    if end == limit {
        return None;
    }
    let (method_end, path_end) = match (method_end, path_end) {
        (Some(m), Some(p)) => (m, p),
        _ => return None,
    };
    if method_end == 0 || method_end > 16 || end - path_end <= HTTP_SLASH.len() || b[path_end + 1..path_end + 6] != HTTP_SLASH {
        return None;
    }
    let mut i = 0;
    while i < method_end {
        if !matches!(b[i], b'A'..=b'Z') {
            return None;
        }
        i += 1;
    }
    Some((end, method_end, path_end))
}
