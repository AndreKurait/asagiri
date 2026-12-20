//! Whether a container plugin may leave `--network=none`: only a share
//! provider (one that adds a way to share) whose `[needs] containers` level is
//! `connect` or `manage`. Every other container plugin stays isolated.

pub(super) fn share_network_allowed_for(adds_share: bool, containers: Option<&str>) -> bool {
    match containers {
        Some(level) => adds_share && (level == "connect" || level == "manage"),
        None => false,
    }
}
