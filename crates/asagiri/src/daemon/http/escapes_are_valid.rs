//! The check that a request path's percent escapes are all well formed, as
//! Go's URL parser (and so Docker) requires before it routes the path.

/// Whether every `%` in a path starts a two-digit hex escape.
// The pinned Verus has no is_ascii_hexdigit, so the hex digit test is a pattern.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn escapes_are_valid(path: &str) -> bool {
    let b = path.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && !(b.len() - i > 2 && matches!(b[i + 1], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') && matches!(b[i + 2], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F')) {
            return false;
        }
        i += 1;
    }
    true
}
