//! Whether the Windows roots with `digest` go to the daemon: they changed
//! since `last` was sent, nothing was sent yet, or `force` (the engine has
//! just started, and may be a new one).

pub(super) fn roots_need_sending(last: Option<&str>, digest: &str, force: bool) -> bool {
    force || last != Some(digest)
}
