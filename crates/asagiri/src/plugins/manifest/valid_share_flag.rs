//! The `asagiri share` flag a plugin's way to share may ask for.

/// Names a share's `flag` can't take: `asagiri share`'s own options, plus `port`
/// (which Asagiri sets itself in a share's values).
/// (`'static` spelled out: the proof turns this const into a function.)
#[allow(clippy::redundant_static_lifetimes)]
pub const SHARE_FLAGS_TAKEN: [&'static str; 7] = ["name", "auth", "no-reserve", "json", "help", "h", "port"];

/// A `asagiri share` flag a plugin may use: a-z, 0-9 and "-", starting with a
/// letter, at most 16 long, and not one of Asagiri's own.
#[allow(clippy::manual_is_ascii_check)]
pub fn valid_share_flag(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 16 || !matches!(bytes[0], b'a'..=b'z') {
        return false;
    }
    let mut index = 0usize;
    while index < bytes.len() {
        if !matches!(bytes[index], b'a'..=b'z' | b'0'..=b'9' | b'-') {
            return false;
        }
        index += 1;
    }
    let mut taken = 0usize;
    while taken < SHARE_FLAGS_TAKEN.len() {
        if SHARE_FLAGS_TAKEN[taken] == s {
            return false;
        }
        taken += 1;
    }
    true
}
