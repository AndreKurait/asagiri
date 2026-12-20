//! How the VM came to an end, from the two flags the VM thread reads when
//! its run returns. Proved for all four inputs by
//! proofs/asagiri-engine-vm-end.rs.

/// How the VM came to an end, for what the log says about it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum VmEnd {
    /// Put to sleep: idle, Stop, or a restart of the VM.
    Slept,
    /// Stopped with the daemon, which was asked to stop.
    ShutDown,
    /// Nobody asked: an error.
    Crashed,
}

pub(super) fn vm_end(sleeping: bool, shutting_down: bool) -> VmEnd {
    if sleeping {
        VmEnd::Slept
    } else if shutting_down {
        VmEnd::ShutDown
    } else {
        VmEnd::Crashed
    }
}
