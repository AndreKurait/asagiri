//! A Docker Hub repository name as the page sends it, read over its bytes:
//! not empty, not starting with `-` (a curl option), no `..`, and only ASCII
//! letters, digits and `_ . - /`, so no different URL can be smuggled in.

pub(super) fn hub_repo_ok(repo: &[u8]) -> bool {
    if repo.is_empty() || repo[0] == b'-' {
        return false;
    }
    let mut index = 0usize;
    while index < repo.len() {
        let b = repo[index];
        if !matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'-' | b'/') {
            return false;
        }
        if b == b'.' && index + 1 < repo.len() && repo[index + 1] == b'.' {
            return false;
        }
        index += 1;
    }
    true
}
