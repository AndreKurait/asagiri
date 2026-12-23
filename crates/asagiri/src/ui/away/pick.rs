//! The `lastSeen` an automatic check counts from, given the showing kept
//! before it.

/// How long after the window came on screen the check that follows still
/// counts from the `lastSeen` before it, in milliseconds (15 minutes): more
/// than the page takes to load and ask, and than the re-check takes to
/// notice a wake (recheck.rs).
const GRACE_MS: u64 = 15 * 60 * 1000;

pub(super) fn pick(saved: Option<u64>, shown: Option<(Option<u64>, u64)>, now_ms: u64) -> Option<u64> {
    match shown {
        Some((before, at)) if now_ms >= at && now_ms - at <= GRACE_MS => before,
        _ => saved,
    }
}
