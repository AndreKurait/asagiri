//! Whether a container that exited restarts under its restart policy, as
//! Docker decides it, and its restart count then. Proved for every input by
//! proofs/asagiri-engine-restart-next-count.rs.

pub(super) fn restart_next_count(policy: &str, max_retries: u32, restart_count: u32, code: i32, stopped_by_user: bool, auto_remove: bool, engine_stop: bool) -> Option<u32> {
    let wants = if policy == "always" || policy == "unless-stopped" {
        !stopped_by_user
    } else if policy == "on-failure" {
        code != 0 && !stopped_by_user && (max_retries == 0 || restart_count < max_retries)
    } else {
        false
    };
    if wants && !auto_remove && !engine_stop { Some(restart_count.saturating_add(1)) } else { None }
}
