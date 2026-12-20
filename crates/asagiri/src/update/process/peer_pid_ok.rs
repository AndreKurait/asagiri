//! Whether the process id the kernel gave for the engine socket's peer may be
//! looked at further: the answer filled exactly the 4 bytes of a pid, and the
//! pid is neither launchd (1), nor no process (0 or below), nor this process.

pub(super) fn peer_pid_ok(length: usize, pid: i32, own: u32) -> bool {
    length == 4 && pid > 1 && pid as u32 != own
}
