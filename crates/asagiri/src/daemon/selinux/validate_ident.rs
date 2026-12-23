//! The SELinux identifier check that keeps `user`, `role`, `type` and
//! `filetype` values from injecting context fields or mount options.

/// Validates a single SELinux identifier (`user`, `role`, `type`, `filetype`):
/// non-empty, `<= 128` bytes, ASCII `[A-Za-z0-9._-]` only (never colons,
/// commas, quotes, slashes, whitespace, or control characters).
pub(crate) fn validate_ident(what: &str, val: &str) -> Result<(), String> {
    let bytes = val.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return Err(format!("invalid SELinux {what} {val:?}"));
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' => index += 1,
            _ => return Err(format!("invalid SELinux {what} {val:?}")),
        }
    }
    Ok(())
}
