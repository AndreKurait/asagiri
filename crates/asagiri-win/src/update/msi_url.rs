//! Where the file name starts in the MSI download URL of a feed, or why the
//! URL is refused: it must be visible ASCII without a backslash, then
//! `https://` with no query or fragment, a `/` after a non-empty authority
//! that has no `@`; `file:///` with no query or fragment only in a debug
//! build. The name is everything after the URL's last `/`.

/// Where the file name starts, or why the URL is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MsiUrl {
    /// The file name is the URL from this byte on, right after its last `/`.
    Name(usize),
    /// Empty, a byte that is not visible ASCII, or a backslash.
    Invalid,
    /// A `?` or `#` in a `file:///` URL.
    FileQuery,
    /// A `?` or `#` in an `https://` URL.
    Query,
    /// No `/` after the authority.
    NoPath,
    /// An empty authority, or one with `@`.
    BadAuthority,
    /// Neither `https://` nor, in a debug build, `file:///`.
    NotHttps,
}

pub(super) fn msi_url_name(url: &[u8], debug: bool) -> MsiUrl {
    let len = url.len();
    if len == 0 {
        return MsiUrl::Invalid;
    }
    let mut index = 0usize;
    while index < len {
        match url[index] {
            b'\\' => return MsiUrl::Invalid,
            0x21..=0x7e => index += 1,
            _ => return MsiUrl::Invalid,
        }
    }
    let file = debug && len >= 8 && url[0] == b'f' && url[1] == b'i' && url[2] == b'l' && url[3] == b'e' && url[4] == b':' && url[5] == b'/' && url[6] == b'/' && url[7] == b'/';
    let https = len >= 8 && url[0] == b'h' && url[1] == b't' && url[2] == b't' && url[3] == b'p' && url[4] == b's' && url[5] == b':' && url[6] == b'/' && url[7] == b'/';
    if !file && !https {
        return MsiUrl::NotHttps;
    }
    let mut at = 8usize;
    while at < len {
        if url[at] == b'?' || url[at] == b'#' {
            return if file { MsiUrl::FileQuery } else { MsiUrl::Query };
        }
        at += 1;
    }
    if !file {
        let mut slash = 8usize;
        let mut userinfo = false;
        while slash < len && url[slash] != b'/' {
            if url[slash] == b'@' {
                userinfo = true;
            }
            slash += 1;
        }
        if slash == len {
            return MsiUrl::NoPath;
        }
        if slash == 8 || userinfo {
            return MsiUrl::BadAuthority;
        }
    }
    let mut start = len;
    while start > 0 && url[start - 1] != b'/' {
        start -= 1;
    }
    MsiUrl::Name(start)
}
