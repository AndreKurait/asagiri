//! The shape of a Docker Hub repository name, read over its bytes: `name` or
//! `namespace/name`, each segment starting and ending with a lowercase letter
//! or digit and holding only those, `.`, `_` and `-`. It keeps `/`, `?`, `#`,
//! `..` and every other byte out of the hub.docker.com URL the name goes into.
//! Some(true) for `namespace/name`, Some(false) for a bare `name` (which is
//! Docker Hub's `library/name`), None for anything else.

pub(super) fn hub_repo_shape(repo: &[u8]) -> Option<bool> {
    if repo.is_empty() || repo.len() > 255 {
        return None;
    }
    // Where the one '/' is; 0 while there is none (a leading '/' is refused).
    let mut slash = 0usize;
    let mut index = 0usize;
    while index < repo.len() {
        let b = repo[index];
        if b == b'/' {
            if slash == 0
                && index > 0
                && index + 1 < repo.len()
                && matches!(repo[index - 1], b'a'..=b'z' | b'0'..=b'9')
                && matches!(repo[index + 1], b'a'..=b'z' | b'0'..=b'9')
            {
                slash = index;
            } else {
                return None;
            }
        } else if !matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-') {
            return None;
        }
        index += 1;
    }
    if matches!(repo[0], b'a'..=b'z' | b'0'..=b'9') && matches!(repo[repo.len() - 1], b'a'..=b'z' | b'0'..=b'9') {
        Some(slash != 0)
    } else {
        None
    }
}
