//! A plugin id, read over its bytes: 2 to 32 bytes of a-z, 0-9 and `-`,
//! neither starting nor ending with `-`, so the id is safe as one file name.

/// `a-z 0-9 -`, starting with a letter or digit: an id safe as a file name.
#[allow(clippy::manual_is_ascii_check)]
pub fn valid_id(s: &str) -> bool {
    let s = s.as_bytes();
    if !(2..=32).contains(&s.len()) || s[0] == b'-' || s[s.len() - 1] == b'-' {
        return false;
    }
    let mut index = 0usize;
    while index < s.len() {
        if !matches!(s[index], b'a'..=b'z' | b'0'..=b'9' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}
