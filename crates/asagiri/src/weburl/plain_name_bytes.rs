//! A plain host name, read over its bytes: ASCII letters, digits, `-` and
//! `_` in dot-separated parts of 1 to 63 bytes, 253 bytes at most in all,
//! not starting or ending with a dot or a dash.

pub(super) fn plain_name_bytes(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 253 {
        return false;
    }
    if matches!(name[0], b'.' | b'-') || matches!(name[name.len() - 1], b'.' | b'-') {
        return false;
    }
    // The length of the part read so far.
    let mut part = 0usize;
    let mut index = 0usize;
    while index < name.len() {
        if name[index] == b'.' {
            if part == 0 {
                return false;
            }
            part = 0;
        } else if matches!(name[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_') {
            // A part holds 63 bytes at most.
            if part == 63 {
                return false;
            }
            part += 1;
        } else {
            return false;
        }
        index += 1;
    }
    true
}
