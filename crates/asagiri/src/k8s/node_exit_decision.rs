//! Whether the node container has stopped or crashed, from the fields of its
//! `/containers/asagiri-k8s/json`: `State.Running == false`, `State.Status`
//! `exited`, `dead` or `created`, or a `RestartCount` above the one seen when
//! the wait began (its `unless-stopped` policy already restarted it). Then the
//! exit code is reported; otherwise nothing.

pub(super) fn node_exit_decision(running: Option<bool>, status: Option<&str>, exit_code: i64, initial_restarts: Option<u64>, restarts: Option<u64>) -> Option<i64> {
    let stopped = match status {
        Some(s) => s == "exited" || s == "dead" || s == "created",
        None => false,
    };
    if matches!(running, Some(false)) || stopped {
        return Some(exit_code);
    }
    match (initial_restarts, restarts) {
        (Some(base), Some(cur)) if cur > base => Some(exit_code),
        _ => None,
    }
}
