//! containerd's identifier rule (`pkg/identifiers`) as a decision on bytes,
//! so that the error text stays with its caller.

/// The longest identifier containerd accepts, in bytes.
pub(super) const MAX_IDENTIFIER: usize = 76;

/// The verdict on an identifier: `Valid`, or refused as `Empty`, `TooLong`
/// (over `MAX_IDENTIFIER` bytes) or `Malformed` (not alphanumeric runs joined
/// by single `.`, `_` or `-`).
pub(super) enum IdentifierCheck {
    Valid,
    Empty,
    TooLong,
    Malformed,
}

/// Checks `^[A-Za-z0-9]+(?:[._-](?:[A-Za-z0-9]+))*$` and the length limit.
pub(super) fn identifier_check(s: &[u8]) -> IdentifierCheck {
    if s.is_empty() {
        return IdentifierCheck::Empty;
    }
    if s.len() > MAX_IDENTIFIER {
        return IdentifierCheck::TooLong;
    }
    let mut after_sep = true;
    let mut index = 0usize;
    while index < s.len() {
        let b = s[index];
        if matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9') {
            after_sep = false;
        } else if matches!(b, b'.' | b'_' | b'-') && !after_sep {
            after_sep = true;
        } else {
            return IdentifierCheck::Malformed;
        }
        index += 1;
    }
    if after_sep { IdentifierCheck::Malformed } else { IdentifierCheck::Valid }
}
