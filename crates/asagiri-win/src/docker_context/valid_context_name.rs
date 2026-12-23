//! Whether a name is one this window hands to `docker context use`, over its
//! bytes: not empty, not starting with `-` (the CLI would read an option),
//! not `.` or `..` (a path component), and only ASCII letters, digits and
//! `_ . + -`, so no space, quote, slash, colon or control byte gets through.

pub(super) fn valid_context_name(name: &[u8]) -> bool {
    if name.is_empty() || name[0] == b'-' {
        return false;
    }
    if name[0] == b'.' && (name.len() == 1 || (name.len() == 2 && name[1] == b'.')) {
        return false;
    }
    let mut index = 0usize;
    while index < name.len() {
        let b = name[index];
        if !matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'+' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
