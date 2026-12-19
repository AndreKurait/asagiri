//! What the webview's in-memory page server (app.rs's WebResourceRequested
//! handler) answers: the page for `GET PAGE_URL`, 404 for anything else.
//! Proved for every method and address by proofs/win-page-answer.rs.

/// The page's address.
pub(crate) const PAGE_URL: &'static str = "https://asagiri.invalid/";

/// What the handler answers a request for `uri` with.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// 200 with the page.
    Page,
    /// 404, nothing else.
    NotFound,
}

/// `method` is compared as `str::eq_ignore_ascii_case("GET")` does, byte by
/// byte; `uri` must be exactly PAGE_URL.
pub(crate) fn answer(method: &str, uri: &str) -> Answer {
    let m = method.as_bytes();
    let get = m.len() == 3 && (m[0] == b'G' || m[0] == b'g') && (m[1] == b'E' || m[1] == b'e') && (m[2] == b'T' || m[2] == b't');
    if get && uri == PAGE_URL { Answer::Page } else { Answer::NotFound }
}
