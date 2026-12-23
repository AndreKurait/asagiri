//! What a configured update feed address (`ASAGIRI_UPDATE_URL`, already
//! trimmed) allows: nothing when it is empty, a fetch when it starts with
//! `https://` or, in a debug build only, `file:///`, and a refusal otherwise.

/// The verdict on a trimmed feed address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FeedAddress {
    /// No feed is configured.
    Disabled,
    /// Neither `https://` nor, in a debug build, `file:///`.
    NotHttps,
    /// The address may be fetched.
    Accepted,
}

pub(super) fn feed_address(url: &[u8], debug: bool) -> FeedAddress {
    let len = url.len();
    if len == 0 {
        return FeedAddress::Disabled;
    }
    if len >= 8 && url[0] == b'h' && url[1] == b't' && url[2] == b't' && url[3] == b'p' && url[4] == b's' && url[5] == b':' && url[6] == b'/' && url[7] == b'/' {
        return FeedAddress::Accepted;
    }
    if debug && len >= 8 && url[0] == b'f' && url[1] == b'i' && url[2] == b'l' && url[3] == b'e' && url[4] == b':' && url[5] == b'/' && url[6] == b'/' && url[7] == b'/' {
        return FeedAddress::Accepted;
    }
    FeedAddress::NotHttps
}
