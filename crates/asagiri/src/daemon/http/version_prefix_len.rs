//! The length of the API version prefix (`/v1.47`) of a request path.

/// Where the path after an API version prefix starts: for `/v`, one or more
/// digits and dots, then `/`, the index of that `/`; 0 for any other path,
/// which is then routed whole.
pub(super) fn version_prefix_len(b: &[u8]) -> usize {
    if b.len() < 2 || b[0] != b'/' || b[1] != b'v' {
        return 0;
    }
    let mut i = 2usize;
    while i < b.len() && matches!(b[i], b'0'..=b'9' | b'.') {
        i += 1;
    }
    if i > 2 && i < b.len() && b[i] == b'/' { i } else { 0 }
}
