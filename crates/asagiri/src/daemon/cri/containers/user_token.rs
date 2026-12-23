//! What one user or group token of a CRI container's user is: the image
//! user's `uid` or `gid` part, or `run_as_username`. A number that is signed
//! or out of range is refused rather than looked up as a name in
//! `/etc/passwd` (CVE-2024-40635 / CVE-2026-46680). The Verus contract uses
//! this body.

/// `u32::MAX`, which Linux reserves as INVALID_UID; ids are below it.
const ID_LIMIT: u64 = 4_294_967_295;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UserToken {
    /// Not a number, or empty: a name the guest looks up in the image.
    Name,
    /// Unsigned decimal digits with a value below `u32::MAX`.
    Id(u32),
    /// A number (after one optional `+` or `-`, all digits) that is signed
    /// or `u32::MAX` or more: refused.
    OutOfRange,
}

// The prover has no u8::is_ascii_digit, so the byte range is spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn user_token(tok: &[u8]) -> UserToken {
    let signed = !tok.is_empty() && (tok[0] == b'+' || tok[0] == b'-');
    let start = if signed { 1 } else { 0 };
    if start == tok.len() {
        return UserToken::Name;
    }
    let mut value: u64 = 0;
    let mut index = start;
    while index < tok.len() {
        if !matches!(tok[index], b'0'..=b'9') {
            return UserToken::Name;
        }
        if value < ID_LIMIT {
            value = value * 10 + (tok[index] - b'0') as u64;
        }
        index += 1;
    }
    if signed || value >= ID_LIMIT {
        return UserToken::OutOfRange;
    }
    UserToken::Id(value as u32)
}
