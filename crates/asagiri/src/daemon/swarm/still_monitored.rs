//! Whether a new task of a rolling update is still being monitored.

/// A task that began running at `running_since` (None: not yet running) is
/// still in its update's monitor period of `monitor` nanoseconds at `now`.
/// The end of the period saturates at `u64::MAX`, so a huge `Monitor` from a
/// service spec keeps the task monitored instead of wrapping around.
pub(super) fn still_monitored(now: u64, running_since: Option<u64>, monitor: u64) -> bool {
    match running_since {
        None => true,
        Some(since) => now < since.saturating_add(monitor),
    }
}
