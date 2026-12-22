//! Whether the engine's answer to a container action means it is done: any
//! 2xx; 304, Docker's answer to Stop on a stopped container or Start on a
//! running one; and 404 for `stop` and `remove` alone, whose goal (no
//! running container) already holds. Every other status is an error.

pub(super) fn status_is_done(status: u16, action: &str) -> bool {
    (200..300).contains(&status) || status == 304 || (status == 404 && (action == "stop" || action == "remove"))
}
