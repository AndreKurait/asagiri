//! How a `--auth` value splits: refused when empty, when it contains CR, LF or
//! NUL, or when the first `:` ends it (an empty password); otherwise either a
//! passcode (no `:`) or a user and password split at the FIRST `:`, later
//! colons belonging to the password. proofs/asagiri-share-auth-split.rs
//! verifies this exact function with Verus.

/// What ShareAuth::parse makes of the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthSplit {
    Empty,
    Control,
    EmptyPassword,
    Passcode,
    UserPass(usize),
}

pub(super) fn auth_split(raw: &[u8]) -> AuthSplit {
    if raw.is_empty() {
        return AuthSplit::Empty;
    }
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\r' || raw[i] == b'\n' || raw[i] == 0 {
            return AuthSplit::Control;
        }
        i += 1;
    }
    let mut colon = 0;
    while colon < raw.len() {
        if raw[colon] == b':' {
            if colon + 1 == raw.len() {
                return AuthSplit::EmptyPassword;
            }
            return AuthSplit::UserPass(colon);
        }
        colon += 1;
    }
    AuthSplit::Passcode
}
