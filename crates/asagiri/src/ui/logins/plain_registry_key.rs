//! A registry key that can go to a credential helper's stdin and into a
//! request: Docker Hub's URL (`hub`), or a host and port of 1 to 253 ASCII
//! letters, digits, `.`, `-`, `:`, `[`, `]` and `_`.

pub(super) fn plain_registry_key(key: &str, hub: &str) -> bool {
    if key == hub {
        return true;
    }
    let bytes = key.as_bytes();
    if bytes.is_empty() || bytes.len() > 253 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'.' | b'-' | b':' | b'[' | b']' | b'_' => index += 1,
            _ => return false,
        }
    }
    true
}
