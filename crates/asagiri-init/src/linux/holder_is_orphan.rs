//! Whether the agent recorded in `agent.lock` may be stopped by `take_over`.

/// `old`, read from the lock, is an agent left running by a daemon that is
/// gone: a real process (above 1), not this one (`own`), whose parent is
/// not a daemon. PID 1 is never stopped: it is an init, and an agent that
/// ran as PID 1 of another PID namespace on a shared data directory reads
/// as this namespace's init.
pub(super) fn holder_is_orphan(old: i32, own: u32, parent_is_daemon: bool) -> bool {
    old > 1 && old as i64 != own as i64 && !parent_is_daemon
}
