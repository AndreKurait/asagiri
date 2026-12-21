//! The local-origin boundary of a browser request, decided from what its
//! Host, Origin and Sec-Fetch-Site headers held. A wrong Host is a
//! misdirected request (DNS rebinding); a foreign Origin or fetch site, or a
//! mutation without the local Origin, is forbidden.

/// One request header as the boundary saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    /// The request did not send it.
    Absent,
    /// Exactly one readable value, and an expected one.
    Expected,
    /// Any other value, several values, or one that is not visible ASCII.
    Unexpected,
}

/// What the boundary lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Allowed,
    Misdirected,
    Forbidden,
}

pub(super) fn boundary_verdict(host: Seen, origin: Seen, fetch_site: Seen, mutation: bool) -> Verdict {
    if !matches!(host, Seen::Expected) {
        return Verdict::Misdirected;
    }
    if matches!(origin, Seen::Unexpected) {
        return Verdict::Forbidden;
    }
    if mutation && !matches!(origin, Seen::Expected) {
        return Verdict::Forbidden;
    }
    if matches!(fetch_site, Seen::Unexpected) {
        return Verdict::Forbidden;
    }
    Verdict::Allowed
}
