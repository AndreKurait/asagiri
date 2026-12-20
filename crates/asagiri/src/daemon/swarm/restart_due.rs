//! The restart policy of a slot whose last task has ended.

/// Whether a slot whose last task ended in `last_state` at `ended_at` gets a
/// new task at `now`. A task shut down on purpose (an update's stop-first, a
/// scale down undone) is replaced at once. One that failed or completed by
/// itself is the restart policy's: `condition` `none` never restarts,
/// `on-failure` not after a completion, any other value always; at most
/// `max_attempts` ended tasks of the current spec (0: no limit), and not
/// before `delay` nanoseconds have passed (saturating at `u64::MAX`).
pub(super) fn restart_due(last_state: &str, condition: &str, attempts: u64, max_attempts: u64, now: u64, ended_at: u64, delay: u64) -> bool {
    if last_state == "shutdown" {
        return true;
    }
    let allowed = condition != "none" && (condition != "on-failure" || last_state != "complete");
    allowed && (max_attempts == 0 || attempts < max_attempts) && now >= ended_at.saturating_add(delay)
}
