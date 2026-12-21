//! A registry image name as the page sends it, read over its bytes: a host
//! before the first `/` of ASCII letters, digits and `. - :`, then a
//! repository of lowercase letters, digits and `. _ - /` that is not empty,
//! starts with neither `-` nor `/` and holds no `..`. So nothing can carry a
//! different URL, a user name or a curl option into the request.

pub(super) fn registry_name_ok(name: &[u8]) -> bool {
    let mut slash = 0usize;
    while slash < name.len() && name[slash] != b'/' {
        if !matches!(name[slash], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'.' | b'-' | b':') {
            return false;
        }
        slash += 1;
    }
    if slash == 0 || slash == name.len() || slash + 1 == name.len() || matches!(name[slash + 1], b'-' | b'/') {
        return false;
    }
    let mut index = slash + 1;
    while index < name.len() {
        let b = name[index];
        if !matches!(b, b'0'..=b'9' | b'a'..=b'z' | b'.' | b'_' | b'-' | b'/') {
            return false;
        }
        if b == b'.' && index + 1 < name.len() && name[index + 1] == b'.' {
            return false;
        }
        index += 1;
    }
    true
}
