//! Whether a container action's HTTP status means the action is done: any
//! 2xx; Docker's 304, "already so" (Stop on a stopped container, Start on a
//! running one); and, for Stop only, 404 (a `--rm` container that already
//! exited and removed itself is already stopped). Proved for every status
//! by proofs/asagiri-ui-done-status.rs.

pub(super) fn done_status(is_stop: bool, status: u16) -> bool {
    matches!(status, 200..=299) || status == 304 || (is_stop && status == 404)
}
