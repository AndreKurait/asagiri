//! Whether the window may go to an address (app.rs's NavigationStarting
//! handler). page.rs's `may_navigate` calls this with PAGE_URL as `page`.
//! Proved for every address by proofs/win-page-may-navigate.rs.

/// Only `page`; and the error page, which NavigateToString starts as
/// `about:blank` or a `data:` address, only when the host itself is showing
/// it (`string_load`). The `data:` test is `str::starts_with("data:")`, byte
/// by byte.
pub(crate) fn may_navigate(uri: &str, page: &str, string_load: bool) -> bool {
    let u = uri.as_bytes();
    let data = u.len() >= 5 && u[0] == b'd' && u[1] == b'a' && u[2] == b't' && u[3] == b'a' && u[4] == b':';
    uri == page || (string_load && (uri.is_empty() || uri == "about:blank" || data))
}
