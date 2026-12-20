//! The HTTP token check (RFC 9110 §5.6.2 `tchar`) that header and trailer
//! names must pass, so a padded, folded or binary name never reads as a
//! framing header.

/// A header name: one or more of HTTP's token characters.
pub(super) fn is_token(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut index = 0usize;
    while index < bytes.len() {
        if !matches!(bytes[index], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~') {
            return false;
        }
        index += 1;
    }
    true
}
