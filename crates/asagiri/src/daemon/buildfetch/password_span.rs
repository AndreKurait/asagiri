//! Where the password of a URL's user information is, as Go's
//! `url.Redacted` finds it: after the scheme's first `://`, in the
//! authority (up to the first `/`, `?` or `#`), the user information runs
//! to the authority's last `@` and the password follows its first `:`.
//! The byte range `(from, to)` of the password, or `None` when the URL has
//! no password.

pub(super) fn password_span(url: &[u8]) -> Option<(usize, usize)> {
    // The scheme ends at the first `://`.
    let mut colon = 0usize;
    loop {
        if url.len() - colon < 3 {
            return None;
        }
        if url[colon] == b':' && url[colon + 1] == b'/' && url[colon + 2] == b'/' {
            break;
        }
        colon += 1;
    }
    // The authority runs to the first `/`, `?` or `#` after it.
    let authority = colon + 3;
    let mut end = authority;
    while end < url.len() {
        if matches!(url[end], b'/' | b'?' | b'#') {
            break;
        }
        end += 1;
    }
    // The user information runs to the last `@` in the authority.
    let mut at = end;
    loop {
        if at == authority {
            return None;
        }
        at -= 1;
        if url[at] == b'@' {
            break;
        }
    }
    // The password follows the first `:` of the user information.
    let mut user_end = authority;
    while user_end < at {
        if url[user_end] == b':' {
            return Some((user_end + 1, at));
        }
        user_end += 1;
    }
    None
}
