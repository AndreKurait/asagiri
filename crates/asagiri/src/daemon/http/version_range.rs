//! Where a request's API version falls against the versions this daemon
//! speaks.

/// Where a requested API version falls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VersionRange {
    /// Older than the minimum.
    TooOld,
    /// From the minimum to the maximum, both included.
    Supported,
    /// Newer than the maximum.
    TooNew,
}

/// `min` and `max` are both included; a version below `min` is too old
/// before it is compared with `max`. `compare` is the parent's
/// `compare_versions`.
pub(super) fn version_range(version: &str, min: &str, max: &str, compare: impl Fn(&str, &str) -> std::cmp::Ordering) -> VersionRange {
    if matches!(compare(version, min), std::cmp::Ordering::Less) {
        VersionRange::TooOld
    } else if matches!(compare(version, max), std::cmp::Ordering::Greater) {
        VersionRange::TooNew
    } else {
        VersionRange::Supported
    }
}
