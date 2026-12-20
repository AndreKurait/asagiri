//! The checks `container.http` makes before any network use. The path must
//! start with `/` and hold no space, DEL or other control byte (CR, LF, tab
//! and NUL among them), so the URL
//! `http://127.0.0.1:<port><path>` can neither change host or port nor split
//! the request line; the method (already ASCII-uppercased) must be one of six;
//! a body may be at most `HTTP_MAX_BYTES` long.

/// The largest request or response body a plugin HTTP call carries (10 MiB).
pub(super) const HTTP_MAX_BYTES: usize = 10 << 20;

/// Why `container.http` refuses a request before sending it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The path does not start with `/`, or holds a byte up to and including
    /// space (0x00-0x20) or DEL (0x7f).
    Path,
    /// The method is not GET, HEAD, POST, PUT, PATCH or DELETE.
    Method,
    /// The body is longer than `HTTP_MAX_BYTES`.
    BodySize,
}

pub(super) fn request_refusal(path: &[u8], method: &[u8], body_len: Option<usize>) -> Option<Refusal> {
    if path.is_empty() || path[0] != b'/' {
        return Some(Refusal::Path);
    }
    let mut index = 0usize;
    while index < path.len() {
        if path[index] <= b' ' || path[index] == 0x7f {
            return Some(Refusal::Path);
        }
        index += 1;
    }
    if !matches!(
        method,
        [b'G', b'E', b'T']
            | [b'H', b'E', b'A', b'D']
            | [b'P', b'O', b'S', b'T']
            | [b'P', b'U', b'T']
            | [b'P', b'A', b'T', b'C', b'H']
            | [b'D', b'E', b'L', b'E', b'T', b'E']
    ) {
        return Some(Refusal::Method);
    }
    match body_len {
        Some(len) if len > HTTP_MAX_BYTES => Some(Refusal::BodySize),
        _ => None,
    }
}
