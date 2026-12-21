//! A plugin file name (an icon, a screenshot, a `.wasm`, a bundle) that is one
//! path component: 1 to 64 ASCII letters, digits, `.`, `_` or `-`, not starting
//! with a dot.

/// A plain file name: no folders, no `..`.
pub fn safe_file_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 || bytes[0] == b'.' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-' => index += 1,
            _ => return false,
        }
    }
    true
}
