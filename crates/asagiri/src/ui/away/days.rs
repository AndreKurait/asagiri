//! Whole days away, counted from the `lastSeen` saved before, once the
//! window was off screen for 14 days or more.

/// How long without the window on screen counts as away: 14 days, in
/// milliseconds.
pub(super) const AFTER_MS: u64 = 14 * DAY_MS;

/// One day in milliseconds.
pub(super) const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// Whole days away, when that is [`AFTER_MS`] or more. `None` when there is
/// no record, when the clock went backwards, or when it is sooner.
pub fn days(last_seen_ms: Option<u64>, now_ms: u64) -> Option<u64> {
    let away = now_ms.checked_sub(last_seen_ms?)?;
    if away >= AFTER_MS { Some(away / DAY_MS) } else { None }
}
