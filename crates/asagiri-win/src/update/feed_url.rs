//! Whether the configured update feed URL (`ASAGIRI_UPDATE_URL`) may be
//! fetched: visible ASCII only, then `https://` with a non-empty authority
//! (the bytes up to the first `/`, `?` or `#`) that has no `@` userinfo and
//! no backslash anywhere after the scheme; `file:///` only in a debug build.

/// Why a feed URL is refused, or that it is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FeedUrl {
    Allowed,
    /// Empty, or a byte that is not visible ASCII.
    Invalid,
    /// Neither `https://` nor, in a debug build, `file:///`.
    NotHttps,
    /// A backslash after `https://`.
    Backslash,
    /// An empty authority, or one with `@`.
    BadAuthority,
}

pub(super) fn check_feed_url(url: &[u8], debug: bool) -> FeedUrl {
    let len = url.len();
    if len == 0 {
        return FeedUrl::Invalid;
    }
    let mut index = 0usize;
    while index < len {
        match url[index] {
            0x21..=0x7e => index += 1,
            _ => return FeedUrl::Invalid,
        }
    }
    if debug && len >= 8 && url[0] == b'f' && url[1] == b'i' && url[2] == b'l' && url[3] == b'e' && url[4] == b':' && url[5] == b'/' && url[6] == b'/' && url[7] == b'/' {
        return FeedUrl::Allowed;
    }
    if len < 8 || url[0] != b'h' || url[1] != b't' || url[2] != b't' || url[3] != b'p' || url[4] != b's' || url[5] != b':' || url[6] != b'/' || url[7] != b'/' {
        return FeedUrl::NotHttps;
    }
    let mut at = 8usize;
    while at < len {
        if url[at] == b'\\' {
            return FeedUrl::Backslash;
        }
        at += 1;
    }
    let mut end = 8usize;
    while end < len {
        let byte = url[end];
        if byte == b'/' || byte == b'?' || byte == b'#' {
            break;
        }
        if byte == b'@' {
            return FeedUrl::BadAuthority;
        }
        end += 1;
    }
    if end == 8 {
        return FeedUrl::BadAuthority;
    }
    FeedUrl::Allowed
}
