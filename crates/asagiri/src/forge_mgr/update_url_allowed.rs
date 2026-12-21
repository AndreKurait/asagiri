//! Whether a Forge feed or download URL may be fetched (forge_mgr.rs's
//! `validate_feed_or_download_url`). Proved for every URL by
//! proofs/asagiri-forge-mgr-update-url-allowed.rs.

/// Any `https://` URL. A plain-HTTP one only when the feed override is
/// itself loopback HTTP, a public key or the loopback opt-in is set
/// (`key_or_opt_in`), and the URL is loopback HTTP too. `is_loopback_http`
/// is the parent's check.
pub(super) fn update_url_allowed(url: &str, feed_override: Option<&str>, key_or_opt_in: bool, is_loopback_http: impl Fn(&str) -> bool) -> bool {
    let b = url.as_bytes();
    if b.len() >= 8
        && b[0] == b'h'
        && b[1] == b't'
        && b[2] == b't'
        && b[3] == b'p'
        && b[4] == b's'
        && b[5] == b':'
        && b[6] == b'/'
        && b[7] == b'/'
    {
        return true;
    }
    match feed_override {
        Some(feed) => key_or_opt_in && is_loopback_http(feed) && is_loopback_http(url),
        None => false,
    }
}
