//! Where the password starts in decoded Basic credentials: the user name
//! before the first `:` must be exactly `asagiri`, and the password after it
//! at most PASSWORD_MAX bytes (a `:` inside the password is part of it).

/// The longest browser password, in bytes.
pub(super) const PASSWORD_MAX: usize = 256;

pub(super) fn password_start(decoded: &[u8]) -> Option<usize> {
    if decoded.len() < 8
        || decoded[0] != b'a'
        || decoded[1] != b's'
        || decoded[2] != b'a'
        || decoded[3] != b'g'
        || decoded[4] != b'i'
        || decoded[5] != b'r'
        || decoded[6] != b'i'
        || decoded[7] != b':'
        || decoded.len() - 8 > PASSWORD_MAX
    {
        return None;
    }
    Some(8)
}
