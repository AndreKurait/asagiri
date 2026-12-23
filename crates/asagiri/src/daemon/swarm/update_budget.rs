//! How many out-of-date tasks a rolling update may replace now.

/// The update's budget of slots to replace: none when no update is `active`
/// (none running, or paused), no limit for `parallelism` 0, else what
/// `parallelism` leaves after `in_flight` tasks, once nothing is in flight
/// and the newest new task (`last_new`, the time it began running; 0 when
/// none has run yet) has been monitored for `monitor` and the update's
/// `update_delay` has passed. Every sum saturates at `u64::MAX`.
pub(super) fn update_budget(active: bool, parallelism: u64, in_flight: u64, now: u64, last_new: u64, monitor: u64, update_delay: u64) -> u64 {
    if !active {
        0
    } else if parallelism == 0 {
        u64::MAX
    } else if in_flight == 0 && now >= last_new.saturating_add(monitor).saturating_add(update_delay) || last_new == 0 {
        parallelism.saturating_sub(in_flight)
    } else {
        0
    }
}
