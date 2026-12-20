//! A credential helper's name is part of a file name,
//! `docker-credential-<name>`: nothing that could leave the folder.

pub(super) fn valid_helper(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes[0] == b'.' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.' => index += 1,
            _ => return false,
        }
    }
    true
}
