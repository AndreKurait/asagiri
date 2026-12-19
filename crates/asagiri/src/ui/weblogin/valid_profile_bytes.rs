//! An AWS profile name as the CLI allows it, read over its bytes: nonempty,
//! not starting with `-` (so never an option), and only ASCII letters,
//! digits and `-_.@+`.

pub(super) fn valid_profile_bytes(p: &[u8]) -> bool {
    if p.is_empty() || p[0] == b'-' {
        return false;
    }
    let mut index = 0usize;
    while index < p.len() {
        if !matches!(p[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.' | b'@' | b'+') {
            return false;
        }
        index += 1;
    }
    true
}
